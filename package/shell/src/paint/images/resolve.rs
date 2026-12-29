//! Image URI resolution: `data:` URIs decode inline, `file://` and plain
//! paths read from disk (relative ones against the bundle's directory,
//! see `assets`). http(s) sources go through `remote` instead.

use std::path::PathBuf;

use super::decode::base64_decode;

/// URI -> raw bytes: data: URIs decode inline; file:// and plain paths
/// read from disk, relative ones against the bundle's directory.
pub(crate) fn load_bytes(uri: &str) -> Result<Vec<u8>, String> {
    if let Some(rest) = uri.strip_prefix("data:") {
        let (header, payload) = rest.split_once(',').ok_or("malformed data: URI")?;
        // Only a ";base64" header makes the payload base64; otherwise it is
        // text with percent escapes, as SVG data URIs usually are.
        if header.split(';').any(|p| p.eq_ignore_ascii_case("base64")) {
            return base64_decode(payload).map_err(|e| format!("bad base64 in data: URI: {e}"));
        }
        return Ok(percent_decode(payload));
    }
    if super::is_remote(uri) {
        return Err("not a local source".into());
    }
    if uri.starts_with("blob:") {
        return crate::native::blobs::read_url(uri);
    }
    let Some(path) = uri.strip_prefix("file://") else {
        return read_file(uri.into());
    };
    // Most libraries escape a file's URL and some do not, so try both.
    match crate::file_url::path(uri) {
        Ok(unescaped) if unescaped.exists() => read_file(unescaped),
        _ => read_file(path.into()),
    }
}

fn read_file(mut path: PathBuf) -> Result<Vec<u8>, String> {
    if path.is_relative() {
        if let Some(base) = crate::assets::base_dir() {
            path = base.join(path);
        }
    }
    std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The bytes a percent-encoded payload stands for. Any other byte, even a
/// raw one, stands for itself.
fn percent_decode(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        match (first, tail.get(..2).and_then(escaped_byte)) {
            (b'%', Some(byte)) => {
                out.push(byte);
                rest = &tail[2..];
            }
            _ => {
                out.push(first);
                rest = tail;
            }
        }
    }
    out
}

/// The byte a `%XX` escape's two digits stand for, if they are hex digits.
fn escaped_byte(digits: &[u8]) -> Option<u8> {
    let digits = std::str::from_utf8(digits).ok()?;
    if digits.bytes().all(|c| c.is_ascii_hexdigit()) {
        u8::from_str_radix(digits, 16).ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_data_uris_fail_to_load() {
        assert!(load_bytes("data:image/png;base64").is_err(), "no comma");
        assert!(
            load_bytes("data:image/png;base64,!!!").is_err(),
            "bad base64"
        );
    }

    #[test]
    fn a_data_uri_without_base64_is_percent_decoded() {
        // %23 is '#', %3C is '<', %2f is '/'; a malformed escape stays as typed.
        let uri = "data:image/svg+xml;utf8,<svg a='%23f00'>%3C%2f%zz</svg>";
        let bytes = load_bytes(uri).expect("text data uri");
        assert_eq!(bytes, b"<svg a='#f00'></%zz</svg>");
    }
}
