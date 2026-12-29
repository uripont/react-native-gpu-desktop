//! `Networking`: what `fetch` and `XMLHttpRequest` stand on. Each request
//! runs on a thread of its own and reports through device events, in the
//! shapes React Native's `XMLHttpRequest.js` expects. What talks to servers
//! is in `http`; local URLs are answered here.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::{json, Map, Value};

use super::{blobs, http, Host, Module};
use crate::paint::images::{is_remote, load_bytes};

/// The least time between two progress events of one request.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(50);

/// The boundary between the parts of a form. Fixed, and unlikely enough in
/// a body to need no search for it.
const BOUNDARY: &str = "rngpu-form-boundary-7d8f3b1c5a92e604";

pub(super) fn module(host: &Host) -> Module {
    let host = host.clone();
    let running: Rc<RefCell<Running>> = Rc::default();
    let aborting = running.clone();
    Module::new()
        .callback("sendRequest", move |args| {
            let request = Request::parse(args.first().unwrap_or(&Value::Null));
            let (id, aborted) = running.borrow_mut().start();
            let reply = Reply {
                id,
                aborted,
                host: host.clone(),
            };
            std::thread::spawn(move || {
                let (error, timed_out) = match request
                    .map_err(Failure::from)
                    .and_then(|request| request.run(&reply))
                {
                    Ok(()) => (Value::Null, false),
                    Err(e) => (e.message.into(), e.timed_out),
                };
                reply.emit("didCompleteNetworkResponse", vec![error, timed_out.into()]);
            });
            vec![id.into()]
        })
        .method("abortRequest", move |args| {
            let id = args.first().and_then(Value::as_u64).unwrap_or(0);
            if let Some(aborted) = aborting.borrow_mut().requests.remove(&id) {
                aborted.store(true, Ordering::Relaxed);
            }
            Ok(Value::Null)
        })
        .callback("clearCookies", |_| vec![http::clear_cookies().into()])
}

#[derive(Default)]
struct Running {
    last_id: u64,
    /// The abort flags of requests, each also held by its thread.
    requests: HashMap<u64, Arc<AtomicBool>>,
}

impl Running {
    fn start(&mut self) -> (u64, Arc<AtomicBool>) {
        self.requests.retain(|_, flag| Arc::strong_count(flag) > 1);
        self.last_id += 1;
        let aborted = Arc::new(AtomicBool::new(false));
        self.requests.insert(self.last_id, aborted.clone());
        (self.last_id, aborted)
    }
}

/// Where one request reports.
#[derive(Clone)]
pub(super) struct Reply {
    id: u64,
    aborted: Arc<AtomicBool>,
    host: Host,
}

impl Reply {
    pub(super) fn is_aborted(&self) -> bool {
        self.aborted.load(Ordering::Relaxed)
    }

    /// An event about this request: its id, then `rest`. Silent once
    /// aborted, as XMLHttpRequest has by then forgotten the id.
    pub(super) fn emit(&self, event: &str, mut rest: Vec<Value>) {
        if self.is_aborted() {
            return;
        }
        rest.insert(0, self.id.into());
        self.host.emit(event, rest);
    }
}

pub(super) struct Failure {
    pub(super) message: String,
    pub(super) timed_out: bool,
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Failure {
            message,
            timed_out: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ResponseType {
    Text,
    Base64,
    Blob,
}

enum Target {
    Http(Head),
    /// A `file:`, `data:` or `blob:` URL or the path of an asset, as an app
    /// reads what a picker gave it.
    Local(String),
}

/// The first lines of an HTTP request.
#[cfg_attr(not(feature = "networking"), allow(dead_code))]
pub(super) struct Head {
    pub(super) method: String,
    pub(super) url: String,
    pub(super) headers: Vec<(String, String)>,
}

/// A server's answer, its status and headers already reported.
pub(super) struct Answer {
    pub(super) reader: Box<dyn Read>,
    /// The length of what `reader` gives, when the server says.
    pub(super) total: Option<u64>,
    pub(super) content_type: String,
}

/// A request as `RCTNetworking.sendRequest` describes it.
struct Request {
    target: Target,
    body: Vec<u8>,
    response_type: ResponseType,
    /// Report the response as it arrives rather than once at the end.
    incremental: bool,
    timeout: Option<Duration>,
    /// Send and store cookies.
    credentials: bool,
}

impl Request {
    fn parse(query: &Value) -> Result<Self, String> {
        let url = query["url"].as_str().ok_or("the request has no URL")?;
        let (body, form_type) = read_body(&query["data"])?;
        let target = if is_remote(url) {
            Target::Http(Self::head(url, query, form_type))
        } else {
            Target::Local(url.to_owned())
        };
        Ok(Self {
            target,
            body,
            response_type: match query["responseType"].as_str() {
                Some("base64") => ResponseType::Base64,
                Some("blob") => ResponseType::Blob,
                _ => ResponseType::Text,
            },
            incremental: query["incrementalUpdates"].as_bool().unwrap_or(false),
            timeout: query["timeout"]
                .as_f64()
                .filter(|ms| *ms >= 1.0)
                .map(|ms| Duration::from_millis(ms as u64)),
            credentials: query["withCredentials"].as_bool().unwrap_or(true),
        })
    }

    /// The method, URL and headers.
    fn head(url: &str, query: &Value, form_type: Option<String>) -> Head {
        let mut headers = Vec::new();
        for (name, value) in query["headers"].as_object().into_iter().flatten() {
            // The body's own length counts, whatever the caller thinks.
            if name.eq_ignore_ascii_case("content-length") {
                continue;
            }
            let value = value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned);
            headers.push((name.clone(), value));
        }
        let has_type = |(name, _): &(String, String)| name.eq_ignore_ascii_case("content-type");
        if let Some(form_type) = form_type.filter(|_| !headers.iter().any(has_type)) {
            headers.push(("content-type".into(), form_type));
        }
        Head {
            method: query["method"].as_str().unwrap_or("GET").into(),
            url: url.into(),
            headers,
        }
    }

    fn run(self, reply: &Reply) -> Result<(), Failure> {
        let answer = match self.target {
            Target::Http(head) => {
                http::send(head, self.body, self.timeout, self.credentials, reply)?
            }
            Target::Local(url) => {
                let bytes = load_bytes(&url)?;
                let content_type = local_type(&url).to_owned();
                let mut headers = Map::new();
                if !content_type.is_empty() {
                    headers.insert("content-type".into(), content_type.as_str().into());
                }
                reply.emit(
                    "didReceiveNetworkResponse",
                    vec![200.into(), headers.into(), url.into()],
                );
                Answer {
                    total: Some(bytes.len() as u64),
                    reader: Box::new(Cursor::new(bytes)),
                    content_type,
                }
            }
        };
        receive(answer, self.response_type, self.incremental, reply)
    }
}

/// The content type a `data:` URL names. The others have none to tell.
fn local_type(url: &str) -> &str {
    let Some((header, _)) = url.strip_prefix("data:").and_then(|u| u.split_once(',')) else {
        return "";
    };
    match header.strip_suffix(";base64").unwrap_or(header) {
        "" => "text/plain;charset=US-ASCII",
        named => named,
    }
}

/// Read the response to its end, telling JavaScript about it on the way.
fn receive(
    answer: Answer,
    response_type: ResponseType,
    incremental: bool,
    reply: &Reply,
) -> Result<(), Failure> {
    let Answer {
        mut reader,
        total,
        content_type,
    } = answer;
    let charset = content_type.split(';').find_map(|parameter| {
        let (name, value) = parameter.split_once('=')?;
        name.trim()
            .eq_ignore_ascii_case("charset")
            .then(|| value.trim().trim_matches('"'))
    });
    let stream_text = incremental && response_type == ResponseType::Text;
    let total_json = total.map_or(json!(-1), Value::from);
    let mut progress = Progress::new(total.unwrap_or(0));
    let mut chunk = vec![0; 64 * 1024];
    // Everything received, or with `stream_text` what was not sent yet.
    let mut bytes = Vec::new();
    loop {
        let n = reader.read(&mut chunk).map_err(http::read_failure)?;
        if n == 0 || reply.is_aborted() {
            break;
        }
        bytes.extend_from_slice(&chunk[..n]);
        progress.done += n as u64;
        if stream_text {
            // Hold back the start of a character still on its way.
            let complete = if charset.is_some_and(is_latin1) {
                bytes.len()
            } else {
                complete_utf8(&bytes)
            };
            let text = text(&bytes[..complete], charset);
            bytes.drain(..complete);
            reply.emit(
                "didReceiveNetworkIncrementalData",
                vec![text.into(), progress.done.into(), total_json.clone()],
            );
        } else if incremental && progress.due() {
            reply.emit(
                "didReceiveNetworkDataProgress",
                vec![progress.done.into(), total_json.clone()],
            );
        }
    }
    let data = match response_type {
        ResponseType::Text if stream_text => {
            if !bytes.is_empty() {
                reply.emit(
                    "didReceiveNetworkIncrementalData",
                    vec![
                        text(&bytes, charset).into(),
                        progress.done.into(),
                        total_json,
                    ],
                );
            }
            return Ok(());
        }
        ResponseType::Text => text(&bytes, charset).into(),
        ResponseType::Base64 => BASE64.encode(&bytes).into(),
        // Not after an abort: nobody would be left to release it.
        ResponseType::Blob if reply.is_aborted() => return Ok(()),
        ResponseType::Blob => blobs::add(bytes, content_type.split(';').next().unwrap_or("")),
    };
    reply.emit("didReceiveNetworkData", vec![data]);
    Ok(())
}

/// How many leading bytes end on a character boundary. Bytes that can
/// never become UTF-8 count as complete.
fn complete_utf8(bytes: &[u8]) -> usize {
    for back in 1..=bytes.len().min(3) {
        let at = bytes.len() - back;
        let needed = match bytes[at] {
            0xc0..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf7 => 4,
            0x80..=0xbf => continue,
            _ => return bytes.len(),
        };
        return if needed > back { at } else { bytes.len() };
    }
    bytes.len()
}

/// The bytes of a request's body (`convertRequestBody.js`), and the
/// content type when it is a form.
fn read_body(data: &Value) -> Result<(Vec<u8>, Option<String>), String> {
    let decode = |text: &str| BASE64.decode(text).map_err(|e| e.to_string());
    if let Some(text) = data["string"].as_str() {
        return Ok((text.into(), None));
    }
    if let Some(text) = data["base64"].as_str() {
        return Ok((decode(text)?, None));
    }
    if data["blob"].is_object() {
        return Ok((blobs::read(&data["blob"])?, None));
    }
    if let Some(uri) = data["uri"].as_str() {
        return Ok((load_bytes(uri)?, None));
    }
    let Some(parts) = data["formData"].as_array() else {
        return Ok((Vec::new(), None));
    };
    let mut body = Vec::new();
    for part in parts {
        body.extend(format!("--{BOUNDARY}\r\n").bytes());
        for (name, value) in part["headers"].as_object().into_iter().flatten() {
            let value = value.as_str().unwrap_or("");
            if value.contains(['\r', '\n']) || name.contains(['\r', '\n']) {
                return Err(format!("a form part's {name} header has a line break"));
            }
            body.extend(format!("{name}: {value}\r\n").bytes());
        }
        body.extend(b"\r\n");
        if let Some(text) = part["string"].as_str() {
            body.extend(text.bytes());
        } else if let Some(uri) = part["uri"].as_str() {
            body.extend(load_bytes(uri)?);
        } else if part["_data"].is_object() {
            // A Blob, spread into the part by `FormData.getParts`.
            body.extend(blobs::read(&part["_data"])?);
        } else {
            return Err("a form part must be a string, a blob or have a uri".into());
        }
        body.extend(b"\r\n");
    }
    body.extend(format!("--{BOUNDARY}--\r\n").bytes());
    let form_type = format!("multipart/form-data; boundary={BOUNDARY}");
    Ok((body, Some(form_type)))
}

/// Text in the encoding a server or a caller named. Latin-1 is the only
/// one besides UTF-8 still common enough to matter.
pub(super) fn text(bytes: &[u8], encoding: Option<&str>) -> String {
    if encoding.is_some_and(is_latin1) {
        return bytes.iter().map(|&b| char::from(b)).collect();
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

fn is_latin1(encoding: &str) -> bool {
    ["iso-8859-1", "latin1", "windows-1252"]
        .iter()
        .any(|name| encoding.eq_ignore_ascii_case(name))
}

/// Bytes moved, and when that was last worth an event.
pub(super) struct Progress {
    pub(super) done: u64,
    pub(super) total: u64,
    told: Instant,
}

impl Progress {
    pub(super) fn new(total: u64) -> Self {
        Self {
            done: 0,
            total,
            told: Instant::now(),
        }
    }

    pub(super) fn due(&mut self) -> bool {
        let due = self.done == self.total || self.told.elapsed() >= PROGRESS_INTERVAL;
        if due {
            self.told = Instant::now();
        }
        due
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::{Message, Modules};
    use super::*;
    use std::sync::mpsc::channel;

    /// Send a request and collect its events until it completes.
    pub(in crate::native) fn events_of(query: &Value) -> Vec<(String, Value)> {
        let modules = Modules::new();
        let (woken, wakes) = channel();
        modules.set_wake(move || {
            let _ = woken.send(());
        });
        let args = json!([query]).to_string();
        let id = modules.call("Networking", "sendRequest", &args, 0).unwrap();
        assert_eq!(id.as_deref(), Some("[1]"));
        let mut events = Vec::new();
        loop {
            wakes.recv_timeout(Duration::from_secs(20)).unwrap();
            while let Some(message) = modules.next_message() {
                let Message::Emit { event, payload } = message else {
                    panic!("only events expected");
                };
                let last = event == "didCompleteNetworkResponse";
                events.push((event, payload));
                if last {
                    return events;
                }
            }
        }
    }

    #[test]
    fn a_local_url_answers_like_a_server() {
        let events = events_of(&json!({
            "method": "GET", "url": "data:text/plain,h%C3%A9", "responseType": "text",
        }));
        let payloads: Vec<&Value> = events.iter().map(|(_, payload)| payload).collect();
        assert_eq!(payloads[0][1], 200);
        assert_eq!(payloads[0][2]["content-type"], "text/plain");
        assert_eq!(*payloads[1], json!([1, "hé"]));

        let missing = events_of(&json!({ "method": "GET", "url": "file:///no/such/file" }));
        assert_eq!(missing.len(), 1);
        assert!(missing[0].1[1].is_string(), "{missing:?}");
    }

    #[test]
    fn streamed_text_never_splits_a_character() {
        assert_eq!(complete_utf8("aé".as_bytes()), 3);
        assert_eq!(complete_utf8(b"a\xc3"), 1);
        assert_eq!(complete_utf8(b"a\xf0\x9f\x98"), 1);
        assert_eq!(complete_utf8("😀".as_bytes()), 4);
        assert_eq!(complete_utf8(b"\x80\x80\x80\x80"), 4);
        assert_eq!(complete_utf8(b""), 0);
    }

    #[test]
    fn form_parts_become_a_multipart_body() {
        let part = |headers: Value| json!({ "formData": [{ "string": "v", "headers": headers }] });
        let (body, form_type) = read_body(&part(
            json!({ "content-disposition": "form-data; name=\"k\"" }),
        ))
        .unwrap();
        assert_eq!(
            String::from_utf8(body).unwrap(),
            format!(
                "--{BOUNDARY}\r\ncontent-disposition: form-data; name=\"k\"\r\n\r\nv\r\n--{BOUNDARY}--\r\n"
            )
        );
        assert!(form_type.unwrap().contains(BOUNDARY));
        assert!(read_body(&part(json!({ "a": "b\r\nc: d" }))).is_err());
    }

    #[test]
    fn text_follows_the_named_encoding() {
        assert_eq!(text("día".as_bytes(), None), "día");
        assert_eq!(text(b"\xef\xbb\xbfa", Some("utf-8")), "a");
        assert_eq!(text(b"d\xeda", Some("ISO-8859-1")), "día");
        assert_eq!(text(b"d\xeda", None), "d\u{fffd}a");
    }

    #[cfg(not(feature = "networking"))]
    #[test]
    fn without_networking_a_server_is_an_error() {
        let events = events_of(&json!({ "method": "GET", "url": "https://example.com/" }));
        assert_eq!(events.len(), 1, "{events:?}");
        assert!(events[0].1[1].as_str().unwrap().contains("networking"));
        assert_eq!(events[0].1[2], false);
    }
}
