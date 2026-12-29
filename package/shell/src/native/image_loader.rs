//! `ImageLoader`: `Image.getSize`, `Image.prefetch` and `Image.queryCache`.
//! Drawing an image does not go through here (see `paint::images`).

use std::sync::Arc;

use serde_json::{json, Map, Value};

use super::{string_arg, Module, Promise};
use crate::paint::images::{fetch, is_cached, is_remote, load_bytes, size_of};
use crate::scene::ImageSource;

pub(super) fn module() -> Module {
    Module::new()
        .promise("getSize", |args, promise| {
            with_size(args, promise, |w, h| json!([w, h]));
        })
        .promise("getSizeWithHeaders", |args, promise| {
            with_size(args, promise, |w, h| json!({ "width": w, "height": h }));
        })
        .promise("prefetchImage", prefetch)
        .promise("prefetchImageWithMetadata", prefetch)
        .promise("queryCache", |args, promise| {
            let uris = args.first().and_then(Value::as_array);
            let cached: Map<String, Value> = uris
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|uri| is_cached(&ImageSource::plain(uri)))
                .map(|uri| (uri.into(), "memory".into()))
                .collect();
            promise.resolve(cached);
        })
}

/// The source a call names: its URI, and the request headers that
/// `getSizeWithHeaders` passes as a second argument (`getSize` passes none).
fn source_arg(args: &[Value]) -> Result<ImageSource, String> {
    let uri = string_arg(args, 0)?;
    let headers = args
        .get(1)
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned())))
        .collect();
    Ok(ImageSource {
        headers,
        ..ImageSource::plain(uri)
    })
}

fn with_size(args: &[Value], promise: Promise, shape: fn(u32, u32) -> Value) {
    let source = match source_arg(args) {
        Ok(source) => source,
        Err(e) => return promise.reject(e),
    };
    let answer = move |uri: &str, bytes: Result<&[u8], String>| {
        promise.settle(bytes.and_then(|bytes| {
            size_of(bytes)
                .map(|(w, h)| shape(w, h))
                .ok_or_else(|| format!("could not get size of {uri}"))
        }));
    };
    if is_remote(&source.uri) {
        let uri = source.uri.clone();
        fetch(Arc::new(source), move |result| {
            answer(&uri, result.as_deref().map_err(Clone::clone));
        });
    } else {
        answer(
            &source.uri,
            load_bytes(&source.uri).as_deref().map_err(Clone::clone),
        );
    }
}

fn prefetch(args: &[Value], promise: Promise) {
    match string_arg(args, 0) {
        Ok(uri) if is_remote(uri) => {
            fetch(Arc::new(ImageSource::plain(uri)), |result| {
                promise.settle(result.map(|_| true.into()))
            });
        }
        // A local image has nothing to wait for.
        Ok(_) => promise.resolve(true),
        Err(e) => promise.reject(e),
    }
}
