//! Blobs: bytes JavaScript refers to by id, so that a download or a file
//! never has to become a string. `BlobModule` and `FileReaderModule`.
//!
//! The store is process-wide because a blob's collector runs wherever the
//! garbage collector finalizes it, on any thread.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::{json, Value};

use super::websocket::Sockets;
use super::{string_arg, Module};

type Store = HashMap<String, Arc<[u8]>>;

static BLOBS: LazyLock<Mutex<Store>> = LazyLock::new(Mutex::default);

fn blobs() -> MutexGuard<'static, Store> {
    BLOBS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Store bytes that came from outside JavaScript, as the `BlobData` React
/// Native makes a `Blob` from.
pub(super) fn add(bytes: Vec<u8>, mime: &str) -> Value {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = format!("rngpu-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let size = bytes.len();
    blobs().insert(id.clone(), bytes.into());
    json!({ "blobId": id, "offset": 0, "size": size, "type": mime })
}

/// Forget a blob. Unknown ids are fine: JavaScript may close a blob before
/// it is collected.
pub(crate) fn release(id: &str) {
    blobs().remove(id);
}

/// The bytes a `BlobData` stands for: a slice shares its parent's.
pub(super) fn read(data: &Value) -> Result<Vec<u8>, String> {
    let number = |key: &str| data[key].as_u64().and_then(|n| usize::try_from(n).ok());
    let id = data["blobId"].as_str().ok_or("not a blob")?;
    read_range(id, number("offset").unwrap_or(0), number("size"))
}

/// The bytes behind a `URL.createObjectURL`: `blob:<id>?offset=..&size=..`.
pub(crate) fn read_url(url: &str) -> Result<Vec<u8>, String> {
    let rest = url.strip_prefix("blob:").ok_or("not a blob: URL")?;
    let (id, query) = rest.split_once('?').unwrap_or((rest, ""));
    let number = |key: &str| {
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix(key)?.strip_prefix('=')?.parse().ok())
    };
    read_range(id, number("offset").unwrap_or(0), number("size"))
}

fn read_range(id: &str, offset: usize, size: Option<usize>) -> Result<Vec<u8>, String> {
    let bytes = blobs()
        .get(id)
        .cloned()
        .ok_or_else(|| format!("no blob {id}: it was closed"))?;
    let end = size.map_or(bytes.len(), |size| offset.saturating_add(size));
    let range: Range<usize> = offset..end;
    bytes
        .get(range)
        .map(<[u8]>::to_vec)
        .ok_or_else(|| format!("blob {id} has only {} bytes", bytes.len()))
}

/// `createFromParts`: strings and blobs, one after the other.
fn join(parts: &Value) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    for part in parts.as_array().ok_or("the parts must be an array")? {
        match part["type"].as_str() {
            Some("string") => bytes.extend(part["data"].as_str().unwrap_or("").as_bytes()),
            Some("blob") => bytes.extend(read(&part["data"])?),
            _ => return Err("a blob part must be a string or a blob".into()),
        }
    }
    Ok(bytes)
}

pub(super) fn module(sockets: &Rc<Sockets>) -> Module {
    let [add, remove, send] = [(); 3].map(|()| sockets.clone());
    let socket_id = |args: &[Value], index: usize| args.get(index).and_then(Value::as_u64);
    Module::new()
        .constant("BLOB_URI_SCHEME", "blob")
        .constant("BLOB_URI_HOST", Value::Null)
        // The networking module always answers `responseType: 'blob'`.
        .method("addNetworkingHandler", |_| Ok(Value::Null))
        .method("addWebSocketHandler", move |args| {
            add.receive_blobs(socket_id(args, 0), true);
            Ok(Value::Null)
        })
        .method("removeWebSocketHandler", move |args| {
            remove.receive_blobs(socket_id(args, 0), false);
            Ok(Value::Null)
        })
        .method("sendOverSocket", move |args| {
            let bytes = read(args.first().unwrap_or(&Value::Null))?;
            send.send_binary(socket_id(args, 1), bytes);
            Ok(Value::Null)
        })
        .method("createFromParts", |args| {
            let bytes = join(args.first().unwrap_or(&Value::Null))?;
            let id = string_arg(args, 1)?;
            blobs().insert(id.into(), bytes.into());
            Ok(Value::Null)
        })
        .method("release", |args| {
            release(string_arg(args, 0)?);
            Ok(Value::Null)
        })
}

pub(super) fn file_reader() -> Module {
    fn blob(args: &[Value]) -> Result<Vec<u8>, String> {
        read(args.first().unwrap_or(&Value::Null))
    }
    Module::new()
        .promise("readAsDataURL", |args, promise| {
            let mime = args.first().and_then(|blob| blob["type"].as_str());
            let mime = mime
                .filter(|t| !t.is_empty())
                .unwrap_or("application/octet-stream");
            promise.settle(
                blob(args)
                    .map(|bytes| format!("data:{mime};base64,{}", BASE64.encode(bytes)).into()),
            );
        })
        .promise("readAsText", |args, promise| {
            let encoding = args.get(1).and_then(Value::as_str);
            promise
                .settle(blob(args).map(|bytes| super::networking::text(&bytes, encoding).into()));
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_join_and_slices_read_their_range() {
        let first = add("héllo ".into(), "text/plain");
        let parts = json!([
            { "type": "blob", "data": first },
            { "type": "string", "data": "wörld" },
        ]);
        let joined = join(&parts).unwrap();
        assert_eq!(joined, "héllo wörld".as_bytes());

        let mut blob = add(joined, "");
        blob["offset"] = json!(7);
        blob["size"] = json!(2);
        assert_eq!(read(&blob).unwrap(), b"w\xc3");
        blob["size"] = json!(900);
        assert!(read(&blob).is_err());
    }

    #[test]
    fn object_urls_read_until_the_blob_is_released() {
        let blob = add(vec![1, 2, 3, 4], "");
        let id = blob["blobId"].as_str().unwrap();
        let url = format!("blob:{id}?offset=1&size=2");
        assert_eq!(read_url(&url).unwrap(), [2, 3]);
        release(id);
        assert!(read_url(&url).unwrap_err().contains("closed"));
    }
}
