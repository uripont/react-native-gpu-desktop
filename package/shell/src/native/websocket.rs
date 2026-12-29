//! `WebSocketModule`. Each socket has a thread that sleeps in the
//! operating system until the server or JavaScript has something to say.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use polling::{Event, Events, Poller};
use serde_json::{json, Value};
use tungstenite::client::IntoClientRequest;
use tungstenite::http::{HeaderName, HeaderValue};
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::protocol::CloseFrame;
use tungstenite::{Error, Message, WebSocket};

use super::{blobs, http, string_arg, Host, Module};

/// How long connecting may take, and the server to answer a close.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

/// The code of a connection that ended without a close frame.
const CLOSED_ABNORMALLY: u16 = 1006;

enum Command {
    Send(Message),
    Close(Option<CloseFrame>),
}

struct Socket {
    commands: Sender<Command>,
    poller: Arc<Poller>,
    /// Binary messages reach JavaScript as blobs rather than base64.
    blobs: Arc<AtomicBool>,
}

/// The open sockets, by the id JavaScript gave them.
#[derive(Default)]
pub(crate) struct Sockets(RefCell<HashMap<u64, Socket>>);

impl Sockets {
    /// Unknown ids are ignored: the socket has closed in the meantime.
    fn command(&self, id: Option<u64>, command: Command) {
        let mut sockets = self.0.borrow_mut();
        let Some(id) = id else { return };
        let Some(socket) = sockets.get(&id) else {
            return;
        };
        if socket.commands.send(command).is_err() || socket.poller.notify().is_err() {
            sockets.remove(&id);
        }
    }

    pub(super) fn send_binary(&self, id: Option<u64>, bytes: Vec<u8>) {
        self.command(id, Command::Send(Message::Binary(bytes.into())));
    }

    pub(super) fn receive_blobs(&self, id: Option<u64>, on: bool) {
        if let Some(socket) = id.and_then(|id| self.0.borrow().get(&id).map(|s| s.blobs.clone())) {
            socket.store(on, Ordering::Relaxed);
        }
    }
}

pub(super) fn module(sockets: &Rc<Sockets>, host: &Host) -> Module {
    let [connect, send, binary, ping, close] = [(); 5].map(|()| sockets.clone());
    let host = host.clone();
    let id = |args: &[Value], index: usize| args.get(index).and_then(Value::as_u64);
    Module::new()
        .method("connect", move |args| {
            let request = request(args)?;
            let id = id(args, 3).ok_or("the socket has no id")?;
            let poller = Arc::new(Poller::new().map_err(|e| e.to_string())?);
            let (commands, received) = channel();
            let blobs = Arc::new(AtomicBool::new(false));
            let socket = Socket {
                commands,
                poller: poller.clone(),
                blobs: blobs.clone(),
            };
            let mut all = connect.0.borrow_mut();
            // The thread of a socket that has closed let go of its share.
            all.retain(|_, socket| Arc::strong_count(&socket.poller) > 1);
            all.insert(id, socket);
            let connection = Connection {
                id,
                host: host.clone(),
                poller,
                commands: received,
                blobs,
            };
            std::thread::spawn(move || connection.run(request));
            Ok(Value::Null)
        })
        .method("send", move |args| {
            let text = string_arg(args, 0)?;
            send.command(id(args, 1), Command::Send(Message::text(text)));
            Ok(Value::Null)
        })
        .method("sendBinary", move |args| {
            let bytes = BASE64
                .decode(string_arg(args, 0)?)
                .map_err(|e| e.to_string())?;
            binary.send_binary(id(args, 1), bytes);
            Ok(Value::Null)
        })
        .method("ping", move |args| {
            let message = Message::Ping(Vec::new().into());
            ping.command(id(args, 0), Command::Send(message));
            Ok(Value::Null)
        })
        .method("close", move |args| {
            let code = args.first().and_then(Value::as_u64).unwrap_or(1000);
            let frame = CloseFrame {
                code: u16::try_from(code).map_or(CloseCode::Normal, CloseCode::from),
                reason: args.get(1).and_then(Value::as_str).unwrap_or("").into(),
            };
            close.command(id(args, 2), Command::Close(Some(frame)));
            Ok(Value::Null)
        })
}

type Request = tungstenite::handshake::client::Request;

/// The URL as the WHATWG WebSocket takes it: http and https name the same
/// connections as ws and wss. React Native's development client passes http.
fn socket_url(url: &str) -> String {
    for (from, to) in [("http://", "ws://"), ("https://", "wss://")] {
        if url
            .get(..from.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(from))
        {
            return format!("{to}{}", &url[from.len()..]);
        }
    }
    url.to_owned()
}

/// `connect(url, protocols, { headers }, id)`.
fn request(args: &[Value]) -> Result<Request, String> {
    let mut request = http::escaped(&socket_url(string_arg(args, 0)?))
        .into_client_request()
        .map_err(|e| e.to_string())?;
    let mut set = |name: &str, value: &str| -> Result<(), String> {
        let name = HeaderName::try_from(name).map_err(|e| e.to_string())?;
        let value = HeaderValue::try_from(value).map_err(|e| e.to_string())?;
        request.headers_mut().insert(name, value);
        Ok(())
    };
    let protocols: Vec<&str> = args
        .get(1)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if !protocols.is_empty() {
        set("sec-websocket-protocol", &protocols.join(", "))?;
    }
    let options = args.get(2).unwrap_or(&Value::Null);
    for (name, value) in options["headers"].as_object().into_iter().flatten() {
        if let Some(value) = value.as_str() {
            set(name, value)?;
        }
    }
    Ok(request)
}

/// A plain or an encrypted connection.
enum Stream {
    Plain(TcpStream),
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}

impl Stream {
    fn connect(url: &tungstenite::http::Uri) -> Result<Self, String> {
        let host = url.host().ok_or("the URL has no host")?;
        // An IPv6 address comes in brackets.
        let host = host.trim_start_matches('[').trim_end_matches(']');
        let tls = url.scheme_str() == Some("wss");
        let port = url.port_u16().unwrap_or(if tls { 443 } else { 80 });
        let mut failure = format!("{host} has no address");
        let addresses = (host, port).to_socket_addrs().map_err(|e| e.to_string())?;
        let tcp = addresses
            .into_iter()
            .find_map(
                |address| match TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) {
                    Ok(tcp) => Some(tcp),
                    Err(e) => {
                        failure = e.to_string();
                        None
                    }
                },
            )
            .ok_or(failure)?;
        // For the handshakes; the open socket does not block at all.
        tcp.set_read_timeout(Some(CONNECT_TIMEOUT))
            .and_then(|()| tcp.set_write_timeout(Some(CONNECT_TIMEOUT)))
            .and_then(|()| tcp.set_nodelay(true))
            .map_err(|e| e.to_string())?;
        if !tls {
            return Ok(Self::Plain(tcp));
        }
        let name = host.to_owned().try_into().map_err(|_| "bad host name")?;
        let session =
            rustls::ClientConnection::new(http::tls_client()?, name).map_err(|e| e.to_string())?;
        Ok(Self::Tls(Box::new(rustls::StreamOwned::new(session, tcp))))
    }

    fn tcp(&self) -> &TcpStream {
        match self {
            Self::Plain(tcp) => tcp,
            Self::Tls(tls) => &tls.sock,
        }
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(tcp) => tcp.read(buf),
            Self::Tls(tls) => tls.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Self::Plain(tcp) => tcp.write(buf),
            Self::Tls(tls) => tls.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Plain(tcp) => tcp.flush(),
            Self::Tls(tls) => tls.flush(),
        }
    }
}

/// How a connection ended.
struct Closed {
    code: u16,
    reason: String,
}

/// One socket, on its own thread.
struct Connection {
    id: u64,
    host: Host,
    poller: Arc<Poller>,
    commands: Receiver<Command>,
    blobs: Arc<AtomicBool>,
}

impl Connection {
    fn run(self, request: Request) {
        let (event, payload) = match self.talk(request) {
            Ok(Closed { code, reason }) => (
                "websocketClosed",
                json!({ "id": self.id, "code": code, "reason": reason, "clean": code != CLOSED_ABNORMALLY }),
            ),
            Err(message) => (
                "websocketFailed",
                json!({ "id": self.id, "message": message }),
            ),
        };
        self.host.emit(event, payload);
    }

    /// Connect, and exchange messages until either side closes.
    fn talk(&self, request: Request) -> Result<Closed, String> {
        let stream = Stream::connect(request.uri())?;
        let (mut socket, response) =
            tungstenite::client(request, stream).map_err(|e| e.to_string())?;
        socket
            .get_ref()
            .tcp()
            .set_nonblocking(true)
            .map_err(|e| e.to_string())?;
        let protocol = response
            .headers()
            .get("sec-websocket-protocol")
            .and_then(|value| value.to_str().ok())
            .unwrap_or("");
        self.host.emit(
            "websocketOpen",
            json!({ "id": self.id, "protocol": protocol }),
        );
        // SAFETY: the socket outlives its registration, which `delete`
        // below ends.
        unsafe {
            self.poller
                .add(socket.get_ref().tcp(), Event::readable(0))
                .map_err(|e| e.to_string())?;
        }
        let end = self.exchange(&mut socket);
        // It is closing either way; the poller goes with this thread.
        let _ = self.poller.delete(socket.get_ref().tcp());
        end
    }

    fn exchange(&self, socket: &mut WebSocket<Stream>) -> Result<Closed, String> {
        let mut events = Events::new();
        let mut closed = None;
        let mut give_up_at: Option<Instant> = None;
        loop {
            loop {
                let outcome = match self.commands.try_recv() {
                    Ok(Command::Send(message)) => socket.write(message),
                    Ok(Command::Close(frame)) => {
                        give_up_at.get_or_insert_with(|| Instant::now() + CLOSE_TIMEOUT);
                        socket.close(frame)
                    }
                    Err(TryRecvError::Empty) => break,
                    // The app is gone.
                    Err(TryRecvError::Disconnected) => return Ok(end(closed)),
                };
                match outcome {
                    // Sending after a close is a mistake JavaScript is told
                    // about by the close itself.
                    Err(Error::Protocol(_)) => {}
                    outcome => {
                        if let Some(over) = settle(outcome, &mut closed)? {
                            return Ok(over);
                        }
                    }
                }
            }
            loop {
                match socket.read() {
                    Ok(Message::Close(frame)) => {
                        closed = Some(frame.map_or(
                            // "No status received".
                            Closed {
                                code: 1005,
                                reason: String::new(),
                            },
                            |frame| Closed {
                                code: frame.code.into(),
                                reason: frame.reason.to_string(),
                            },
                        ));
                        give_up_at.get_or_insert_with(|| Instant::now() + CLOSE_TIMEOUT);
                    }
                    Ok(message) => self.received(message),
                    Err(Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) => {
                        if let Some(over) = settle(Err(e), &mut closed)? {
                            return Ok(over);
                        }
                    }
                }
            }
            let interest = match socket.flush() {
                Err(Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => Event::all(0),
                outcome => {
                    if let Some(over) = settle(outcome, &mut closed)? {
                        return Ok(over);
                    }
                    Event::readable(0)
                }
            };
            let timeout = give_up_at.map(|at| at.saturating_duration_since(Instant::now()));
            if timeout == Some(Duration::ZERO) {
                return Ok(end(closed));
            }
            events.clear();
            self.poller
                .modify(socket.get_ref().tcp(), interest)
                .and_then(|()| self.poller.wait(&mut events, timeout))
                .map_err(|e| e.to_string())?;
        }
    }

    fn received(&self, message: Message) {
        let (kind, data) = match message {
            Message::Text(text) => ("text", text.as_str().into()),
            Message::Binary(bytes) if self.blobs.load(Ordering::Relaxed) => {
                ("blob", blobs::add(bytes.to_vec(), ""))
            }
            Message::Binary(bytes) => ("binary", BASE64.encode(bytes).into()),
            // Pings are answered by the protocol itself.
            _ => return,
        };
        self.host.emit(
            "websocketMessage",
            json!({ "id": self.id, "type": kind, "data": data }),
        );
    }
}

fn end(closed: Option<Closed>) -> Closed {
    closed.unwrap_or(Closed {
        code: CLOSED_ABNORMALLY,
        reason: String::new(),
    })
}

/// Tell the normal end of a connection from a failure and from "not yet".
fn settle(
    outcome: Result<(), Error>,
    closed: &mut Option<Closed>,
) -> Result<Option<Closed>, String> {
    match outcome {
        Ok(()) => Ok(None),
        Err(Error::Io(e)) if e.kind() == ErrorKind::WouldBlock => Ok(None),
        Err(Error::ConnectionClosed | Error::AlreadyClosed) => Ok(Some(end(closed.take()))),
        // After the close frames, how the connection drops means nothing.
        Err(_) if closed.is_some() => Ok(Some(end(closed.take()))),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Message as Queued, Modules};
    use super::*;
    use std::net::TcpListener;

    struct Client {
        modules: Modules,
        wakes: Receiver<()>,
    }

    impl Client {
        fn connect(url: &str) -> Self {
            let modules = Modules::new();
            let (woken, wakes) = channel();
            modules.set_wake(move || {
                let _ = woken.send(());
            });
            let client = Self { modules, wakes };
            client.call("connect", &json!([url, null, { "headers": {} }, 7]));
            client
        }

        fn call(&self, method: &str, args: &Value) {
            self.modules
                .call("WebSocketModule", method, &args.to_string(), 0)
                .unwrap();
        }

        fn next(&self) -> (String, Value) {
            loop {
                match self.modules.next_message() {
                    Some(Queued::Emit { event, payload }) => return (event, payload),
                    Some(_) => panic!("only events expected"),
                    None => self.wakes.recv_timeout(Duration::from_secs(20)).unwrap(),
                }
            }
        }
    }

    /// A server that echoes until the client closes.
    fn echo_server() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let mut socket = tungstenite::accept(listener.accept().unwrap().0).unwrap();
            while let Ok(message) = socket.read() {
                if message.is_text() || message.is_binary() {
                    socket.send(message).unwrap();
                }
            }
        });
        url
    }

    #[test]
    fn messages_go_both_ways_and_a_close_is_clean() {
        let client = Client::connect(&echo_server());
        assert_eq!(client.next().0, "websocketOpen");
        client.call("send", &json!(["héllo", 7]));
        let (event, payload) = client.next();
        assert_eq!(event, "websocketMessage");
        assert_eq!(payload, json!({ "id": 7, "type": "text", "data": "héllo" }));

        client.call("sendBinary", &json!(["AQID", 7]));
        assert_eq!(client.next().1["data"], "AQID");

        client
            .modules
            .call("BlobModule", "addWebSocketHandler", "[7]", 0)
            .unwrap();
        client.call("sendBinary", &json!(["AQID", 7]));
        let (_, payload) = client.next();
        assert_eq!(payload["type"], "blob");
        assert_eq!(blobs::read(&payload["data"]).unwrap(), [1, 2, 3]);

        client.call("close", &json!([4001, "bye", 7]));
        let (event, payload) = client.next();
        assert_eq!(event, "websocketClosed");
        assert_eq!(payload["code"], 4001);
        assert_eq!(payload["reason"], "bye");
    }

    #[test]
    fn a_message_larger_than_the_socket_buffers_arrives_whole() {
        let client = Client::connect(&echo_server());
        client.next();
        let text = "x".repeat(6 * 1024 * 1024);
        client.call("send", &json!([text, 7]));
        assert_eq!(client.next().1["data"].as_str().unwrap().len(), text.len());
    }

    #[test]
    fn http_and_https_urls_name_the_same_sockets() {
        assert_eq!(
            socket_url("http://localhost:8081/hot"),
            "ws://localhost:8081/hot"
        );
        assert_eq!(socket_url("HTTPS://example.com/x"), "wss://example.com/x");
        assert_eq!(socket_url("ws://a/"), "ws://a/");
        assert_eq!(socket_url("h"), "h");
    }

    #[test]
    fn a_refused_connection_fails() {
        let port = {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let client = Client::connect(&format!("ws://127.0.0.1:{port}/"));
        assert_eq!(client.next().0, "websocketFailed");
    }
}
