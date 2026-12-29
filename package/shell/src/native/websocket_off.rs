//! Stand-in for `websocket.rs` when the crate is built without the
//! `networking` feature: every connection fails, as to a server that is not
//! there.

use std::rc::Rc;

use serde_json::{json, Value};

use super::{http, string_arg, Host, Module};

/// No socket opens without the feature.
#[derive(Default)]
pub(crate) struct Sockets;

impl Sockets {
    pub(super) fn send_binary(&self, _id: Option<u64>, _bytes: Vec<u8>) {}

    pub(super) fn receive_blobs(&self, _id: Option<u64>, _on: bool) {}
}

pub(super) fn module(_sockets: &Rc<Sockets>, host: &Host) -> Module {
    let host = host.clone();
    let nothing = |_: &[Value]| Ok(Value::Null);
    Module::new()
        .method("connect", move |args| {
            let message = http::missing(string_arg(args, 0)?);
            host.emit(
                "websocketFailed",
                json!({ "id": args.get(3), "message": message }),
            );
            Ok(Value::Null)
        })
        .method("send", nothing)
        .method("sendBinary", nothing)
        .method("ping", nothing)
        .method("close", nothing)
}
