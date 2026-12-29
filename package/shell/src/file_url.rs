//! Paths as `file://` URLs, which is how JavaScript names files, and back.
//! On Windows `C:\a b` is `file:///C:/a%20b`.

use std::path::{Path, PathBuf};

use url::Url;

/// The URL of an absolute path, with what a URL cannot hold escaped.
pub(crate) fn of(path: &Path) -> String {
    Url::from_file_path(path).map_or_else(
        // Only a relative path has none, and the callers have no such path.
        |()| format!("file://{}", path.display()),
        String::from,
    )
}

/// The path that a `file:` URL or a plain absolute path names. A relative
/// path is refused: it would depend on the working directory.
pub(crate) fn path(url: &str) -> Result<PathBuf, String> {
    let path = if url.starts_with("file:") {
        Url::parse(url).ok().and_then(|url| url.to_file_path().ok())
    } else {
        Some(PathBuf::from(url)).filter(|path| path.is_absolute())
    };
    path.ok_or_else(|| format!("not an absolute path or file URL: {url}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_and_its_url_name_the_same_file() {
        let folder = std::env::temp_dir();
        for name in ["a b", "100%", "%20", "#1", "é", "a+b&c"] {
            let path_there = folder.join(name);
            let url = of(&path_there);
            assert!(url.starts_with("file:///") && !url.contains(' '), "{url}");
            assert_eq!(path(&url), Ok(path_there.clone()), "{url}");
            // `new URL('x', base)` of some libraries drops the empty host.
            let short = url.replacen("file://", "file:", 1);
            assert_eq!(path(&short), Ok(path_there.clone()), "{short}");
            assert_eq!(path(path_there.to_str().unwrap()), Ok(path_there));
        }
        assert!(of(&folder.join("a b")).ends_with("/a%20b"));
        assert_eq!(path(&of(&folder).replace("%20", " ")), Ok(folder));
    }

    #[cfg(windows)]
    #[test]
    fn a_drive_follows_the_third_slash() {
        assert_eq!(of(Path::new(r"C:\a\b.png")), "file:///C:/a/b.png");
        assert_eq!(path("file:///C:/a/b.png"), Ok(PathBuf::from(r"C:\a\b.png")));
    }

    #[test]
    fn relative_paths_are_refused() {
        assert!(path("relative/x").is_err());
        assert!(path("https://example.com/x").is_err());
    }
}
