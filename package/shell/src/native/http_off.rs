//! Stand-in for `http.rs` when the crate is built without the `networking`
//! feature: it has the same entry points, and each answers that a server
//! cannot be reached. `networking` still answers local URLs.

use std::io;
use std::time::Duration;

use super::networking::{Answer, Failure, Head, Reply};
use crate::scene::ImageSource;

/// The error for `url`. Logged too: `fetch` only says that a request failed.
pub(super) fn missing(url: &str) -> String {
    let message = format!(
        "{url}: this app was built without networking (\"features\" in docs/configuration.md)"
    );
    log::error!("{message}");
    message
}

pub(super) fn send(
    head: Head,
    _body: Vec<u8>,
    _timeout: Option<Duration>,
    _credentials: bool,
    _reply: &Reply,
) -> Result<Answer, Failure> {
    Err(missing(&head.url).into())
}

pub(super) fn read_failure(error: io::Error) -> Failure {
    error.to_string().into()
}

pub(super) fn clear_cookies() -> bool {
    false
}

pub(crate) fn download_image(source: &ImageSource) -> Result<Vec<u8>, String> {
    Err(missing(&source.uri))
}
