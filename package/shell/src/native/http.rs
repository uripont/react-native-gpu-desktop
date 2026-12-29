//! The HTTP client that `networking` and images share, and the TLS setup it
//! shares with WebSocket. `http_off.rs` stands in for it in an app without
//! the `networking` feature.

use std::io::{self, Cursor, Read};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use rustls::crypto::CryptoProvider;
use serde_json::{Map, Value};
use ureq::tls::{RootCerts, TlsConfig};
use ureq::{http, Agent, RequestExt, ResponseExt, SendBody};

use super::networking::{Answer, Failure, Head, Progress, Reply};
use crate::scene::ImageSource;

/// What the host says it is, unless the app sets its own `User-Agent`.
const USER_AGENT: &str = concat!("rngpu-shell/", env!("CARGO_PKG_VERSION"));

/// The most an image may weigh.
const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;

/// ring rather than aws-lc, which needs more tools to build on Windows. It
/// is marked deprecated for lacking post-quantum key exchange.
#[allow(deprecated)]
fn crypto() -> Arc<CryptoProvider> {
    static PROVIDER: LazyLock<Arc<CryptoProvider>> =
        LazyLock::new(|| Arc::new(rustls::crypto::ring::default_provider()));
    PROVIDER.clone()
}

/// The TLS setup of `wss:` connections.
pub(super) fn tls_client() -> Result<Arc<rustls::ClientConfig>, String> {
    use rustls_platform_verifier::BuilderVerifierExt;
    let config = rustls::ClientConfig::builder_with_provider(crypto())
        .with_safe_default_protocol_versions()
        .and_then(BuilderVerifierExt::with_platform_verifier)
        .map_err(|e| e.to_string())?
        .with_no_client_auth();
    Ok(Arc::new(config))
}

/// A client with connections and cookies of its own.
fn new_agent() -> Agent {
    Agent::config_builder()
        .http_status_as_error(false)
        // Any method a server understands, and DELETE with a body.
        .allow_non_standard_methods(true)
        .user_agent(USER_AGENT)
        .timeout_connect(Some(Duration::from_secs(60)))
        .tls_config(
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .unversioned_rustls_crypto_provider(crypto())
                .build(),
        )
        .build()
        .new_agent()
}

/// The app's client. Its cookies last as long as the process.
fn agent() -> &'static Agent {
    static AGENT: LazyLock<Agent> = LazyLock::new(new_agent);
    &AGENT
}

/// Forget every cookie. Whether there were any.
pub(super) fn clear_cookies() -> bool {
    let mut jar = agent().cookie_jar_lock();
    let any = jar.iter().next().is_some();
    jar.clear();
    any
}

impl From<ureq::Error> for Failure {
    fn from(error: ureq::Error) -> Self {
        Self {
            timed_out: matches!(error, ureq::Error::Timeout(_)),
            message: error.to_string(),
        }
    }
}

/// What went wrong while reading a body, where ureq's own errors are wrapped.
pub(super) fn read_failure(error: io::Error) -> Failure {
    ureq::Error::from(error).into()
}

/// The URL as browsers and phones send it: a space and other characters that a
/// URL cannot hold are percent-encoded, and a host name is in ASCII.
pub(super) fn escaped(url: &str) -> String {
    url::Url::parse(url).map_or_else(|_| url.to_owned(), String::from)
}

/// Send a request, and report the status and headers of the answer.
pub(super) fn send(
    head: Head,
    body: Vec<u8>,
    timeout: Option<Duration>,
    credentials: bool,
    reply: &Reply,
) -> Result<Answer, Failure> {
    let mut request = http::Request::builder()
        .method(head.method.as_str())
        .uri(escaped(&head.url));
    for (name, value) in &head.headers {
        request = request.header(name, value);
    }
    let (mut parts, ()) = request
        .body(())
        .map_err(|e| format!("{}: {e}", head.url))?
        .into_parts();
    let body = if body.is_empty() {
        SendBody::none()
    } else {
        parts
            .headers
            .insert(http::header::CONTENT_LENGTH, body.len().into());
        SendBody::from_owned_reader(Upload {
            progress: Progress::new(body.len() as u64),
            bytes: Cursor::new(body),
            reply: reply.clone(),
        })
    };
    let fresh;
    let agent = if credentials {
        agent()
    } else {
        fresh = new_agent();
        &fresh
    };
    let request = agent
        .configure_request(http::Request::from_parts(parts, body))
        .timeout_global(timeout)
        .build();
    let response = agent.run(request)?;

    let header = |name| response.headers().get(name)?.to_str().ok();
    let content_type = header(http::header::CONTENT_TYPE).unwrap_or("").to_owned();
    // Compressed, the length says nothing about what will be read.
    let total = if header(http::header::CONTENT_ENCODING).is_none() {
        header(http::header::CONTENT_LENGTH).and_then(|n| n.parse().ok())
    } else {
        None
    };
    reply.emit(
        "didReceiveNetworkResponse",
        vec![
            response.status().as_u16().into(),
            headers_object(response.headers()).into(),
            response.get_uri().to_string().into(),
        ],
    );
    let reader = response
        .into_body()
        .into_with_config()
        .limit(u64::MAX)
        .reader();
    Ok(Answer {
        reader: Box::new(reader),
        total,
        content_type,
    })
}

/// Header names and values, repeated ones joined.
fn headers_object(headers: &http::HeaderMap) -> Map<String, Value> {
    let mut object = Map::new();
    for name in headers.keys() {
        let values: Vec<_> = headers
            .get_all(name)
            .iter()
            .map(|v| String::from_utf8_lossy(v.as_bytes()))
            .collect();
        object.insert(name.to_string(), values.join(", ").into());
    }
    object
}

/// A request's body on its way out.
struct Upload {
    bytes: Cursor<Vec<u8>>,
    progress: Progress,
    reply: Reply,
}

impl Read for Upload {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.reply.is_aborted() {
            return Err(io::Error::other("aborted"));
        }
        let n = self.bytes.read(buf)?;
        self.progress.done += n as u64;
        if n > 0 && self.progress.due() {
            self.reply.emit(
                "didSendNetworkData",
                vec![self.progress.done.into(), self.progress.total.into()],
            );
        }
        Ok(n)
    }
}

/// Download a whole image, with the headers, method and body its source
/// asks for.
pub(crate) fn download_image(source: &ImageSource) -> Result<Vec<u8>, String> {
    let method = if source.method.is_empty() {
        "GET"
    } else {
        source.method.as_str()
    };
    let mut request = http::Request::builder()
        .method(method)
        .uri(escaped(&source.uri));
    for (name, value) in &source.headers {
        request = request.header(name.as_str(), value.as_str());
    }
    let request = request
        .body(source.body.as_slice())
        .map_err(|e| e.to_string())?;
    let response = request
        .with_agent(agent())
        .configure()
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .run()
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("the server answered {}", response.status()));
    }
    let mut bytes = Vec::new();
    response
        .into_body()
        .into_with_config()
        .limit(MAX_IMAGE_BYTES)
        .reader()
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::super::networking::tests::events_of;
    use super::escaped;
    use serde_json::json;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    /// Answer one connection with `response`, and hand back the request.
    fn serve_once(response: Vec<u8>) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let (mut head, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                head += &line;
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            reader.into_inner().write_all(&response).unwrap();
            head + &String::from_utf8(body).unwrap()
        });
        (url, server)
    }

    #[test]
    fn a_url_is_escaped_as_in_a_browser() {
        assert_eq!(
            escaped("https://x.com/my photo.jpg?q=a b&r=%20"),
            "https://x.com/my%20photo.jpg?q=a%20b&r=%20"
        );
        assert_eq!(escaped("no url"), "no url");
    }

    #[test]
    fn a_post_sends_its_body_and_reports_the_response() {
        let (url, server) = serve_once(
            b"HTTP/1.1 201 Created\r\ncontent-length: 3\r\nx-a: 1\r\nx-a: 2\r\n\r\n\xc3\xa9!"
                .into(),
        );
        let events = events_of(&json!({
            "method": "POST", "url": url, "data": { "string": "ping" },
            "headers": { "X-Mine": "yes" }, "responseType": "text",
        }));
        let request = server.join().unwrap().to_lowercase();
        assert!(request.starts_with("post / http/1.1"), "{request}");
        assert!(request.contains("x-mine: yes"), "{request}");
        assert!(!request.contains("chunked"), "{request}");
        assert!(request.ends_with("\r\n\r\nping"), "{request}");
        let names: Vec<&str> = events.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "didSendNetworkData",
                "didReceiveNetworkResponse",
                "didReceiveNetworkData",
                "didCompleteNetworkResponse"
            ]
        );
        assert_eq!(events[0].1, json!([1, 4, 4]));
        assert_eq!(events[1].1[1], 201);
        assert_eq!(events[1].1[2]["x-a"], "1, 2");
        assert_eq!(events[2].1, json!([1, "é!"]));
        assert_eq!(events[3].1, json!([1, null, false]));
    }

    #[test]
    fn a_delete_may_carry_a_body_and_a_get_has_none() {
        let empty = || b"HTTP/1.1 204 No Content\r\n\r\n".to_vec();
        let (url, server) = serve_once(empty());
        events_of(&json!({ "method": "DELETE", "url": url, "data": { "string": "which" } }));
        assert!(server.join().unwrap().ends_with("\r\n\r\nwhich"));
        let (url, server) = serve_once(empty());
        events_of(&json!({ "method": "GET", "url": url, "data": {} }));
        let request = server.join().unwrap().to_lowercase();
        assert!(!request.contains("transfer-encoding"), "{request}");
    }

    #[test]
    fn a_server_that_never_answers_times_out() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let events = events_of(&json!({ "method": "GET", "url": url, "timeout": 100 }));
        let (_, last) = events.last().unwrap();
        assert_eq!(last[2], true, "{last}");
    }

    #[test]
    fn a_refused_connection_is_an_error_not_a_timeout() {
        let port = {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let url = format!("http://127.0.0.1:{port}/");
        let events = events_of(&json!({ "method": "GET", "url": url }));
        assert!(events[0].1[1].is_string());
        assert_eq!(events[0].1[2], false);
    }
}
