//! `RNGPUFiles`: the files an app reads and writes, for `expo-file-system`
//! (its classes and functions are in `libraries/expo/fileSystem.js`).
//! Paths and `file://` URLs go in, URLs come out, and the methods answer at
//! once.
//!
//! The app's folders are `Documents` and `Caches` in its data folder; the
//! bundle's own folder is the bundle directory.

use std::fmt::Display;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};

use super::{blobs, string_arg, Module};
use crate::file_url;

#[derive(Clone, Copy)]
enum Encoding {
    Utf8,
    Base64,
}

/// The module the library's file methods ask for. `data_dir` holds the
/// folders the app has; without it those two are null.
pub(super) fn module(data_dir: Option<PathBuf>) -> Module {
    let documents = data_dir.as_ref().map(|dir| dir.join("Documents"));
    let caches = data_dir.map(|dir| dir.join("Caches"));
    for dir in documents.iter().chain(&caches) {
        // The folders exist before the app asks for them, as on iOS and Android.
        if let Err(e) = fs::create_dir_all(dir) {
            log::warn!("cannot create {}: {e}", dir.display());
        }
    }
    Module::new()
        .constant("documentDirectory", documents.map(|dir| file_url::of(&dir)))
        .constant("cacheDirectory", caches.map(|dir| file_url::of(&dir)))
        .constant(
            "bundleDirectory",
            crate::assets::base_dir().map(file_url::of),
        )
        .method("resolve", |args| {
            let name = args.get(1).and_then(Value::as_str);
            resolve(string_arg(args, 0)?, name).map(Value::String)
        })
        .method("stat", |args| {
            Ok(stat(&path_arg(args, 0)?).unwrap_or(Value::Null))
        })
        .method("list", |args| list(&path_arg(args, 0)?))
        .method("read", |args| {
            let number = |index| args.get(index).and_then(Value::as_u64);
            let part = (number(2).unwrap_or(0), number(3).unwrap_or(u64::MAX));
            read(&path_arg(args, 0)?, encoding_arg(args, 1)?, part)
        })
        .method("mimeType", |args| Ok(mime_type(&path_arg(args, 0)?).into()))
        .method("write", |args| {
            let (path, data) = (path_arg(args, 0)?, string_arg(args, 1)?);
            write(&path, data, encoding_arg(args, 2)?, flag(args, 3)).map(|()| Value::Null)
        })
        // A Blob's data, which a download keeps on this side.
        .method("writeBlob", |args| {
            let path = path_arg(args, 0)?;
            let bytes = blobs::read(args.get(1).unwrap_or(&Value::Null))?;
            fs::write(&path, bytes).map_err(|e| failed(&path, e))?;
            Ok(Value::Null)
        })
        .method("makeDirectory", |args| {
            make_directory(&path_arg(args, 0)?, flag(args, 1)).map(|()| Value::Null)
        })
        .method("remove", |args| {
            remove(&path_arg(args, 0)?).map(|()| Value::Null)
        })
        .method("move", |args| {
            relocate(&path_arg(args, 0)?, &path_arg(args, 1)?, true).map(|()| Value::Null)
        })
        .method("copy", |args| {
            relocate(&path_arg(args, 0)?, &path_arg(args, 1)?, false).map(|()| Value::Null)
        })
}

/// The URI of `uri`, or of the child `name` in it. A child is one name
/// only: `.`, `..` and separators are refused.
fn resolve(uri: &str, name: Option<&str>) -> Result<String, String> {
    let mut path = file_url::path(uri)?;
    if let Some(name) = name {
        let mut parts = Path::new(name).components();
        if !matches!(
            (parts.next(), parts.next()),
            (Some(Component::Normal(_)), None)
        ) {
            return Err(format!("not a file name: {name:?}"));
        }
        path.push(name);
    }
    Ok(file_url::of(&path))
}

/// What `stat` answers, or `None` for a path that does not exist. A folder
/// has no size of its own: the library adds up what is in it.
pub(super) fn stat(path: &Path) -> Option<Value> {
    let meta = fs::metadata(path).ok()?;
    let is_dir = meta.is_dir();
    Some(json!({
        "isDirectory": is_dir,
        "size": (!is_dir).then_some(meta.len()),
        "modified": millis(meta.modified()),
        "created": millis(meta.created()),
    }))
}

/// Milliseconds since the epoch, where the file system keeps the time.
fn millis(time: std::io::Result<SystemTime>) -> Option<u64> {
    let since = time.ok()?.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

/// The entries of a folder, by name: each with its URI and whether it is a
/// folder. A link is not followed.
fn list(path: &Path) -> Result<Value, String> {
    let mut entries = fs::read_dir(path)
        .and_then(|dir| dir.collect::<std::io::Result<Vec<_>>>())
        .map_err(|e| failed(path, e))?;
    entries.sort_by_key(|entry| entry.file_name());
    Ok(Value::Array(
        entries
            .iter()
            .map(|entry| {
                json!({
                    "name": entry.file_name().to_string_lossy(),
                    "uri": file_url::of(&entry.path()),
                    "isDirectory": entry.file_type().is_ok_and(|kind| kind.is_dir()),
                })
            })
            .collect(),
    ))
}

/// `part` is where to start, and how many bytes to read at most.
fn read(path: &Path, encoding: Encoding, part: (u64, u64)) -> Result<Value, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|mut file| {
            file.seek(SeekFrom::Start(part.0))?;
            file.take(part.1).read_to_end(&mut bytes)
        })
        .map_err(|e| failed(path, e))?;
    match encoding {
        Encoding::Utf8 => String::from_utf8(bytes)
            .map(Value::String)
            .map_err(|e| failed(path, e)),
        Encoding::Base64 => Ok(Value::String(STANDARD.encode(bytes))),
    }
}

fn write(path: &Path, data: &str, encoding: Encoding, append: bool) -> Result<(), String> {
    let bytes = match encoding {
        Encoding::Utf8 => data.as_bytes().to_vec(),
        Encoding::Base64 => STANDARD.decode(data).map_err(|e| failed(path, e))?,
    };
    let written = if append {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut file| file.write_all(&bytes))
    } else {
        fs::write(path, &bytes)
    };
    written.map_err(|e| failed(path, e))
}

/// The media type of a file, from its extension, or null.
pub(super) fn mime_type(path: &Path) -> Option<&'static str> {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    Some(match extension.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "heic" => "image/heic",
        "heif" => "image/heif",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "mp4" => "video/mp4",
        "m4v" => "video/x-m4v",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "mkv" => "video/x-matroska",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "pdf" => "application/pdf",
        "css" => "text/css",
        "js" => "text/javascript",
        "txt" => "text/plain",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "json" => "application/json",
        "xml" => "application/xml",
        "zip" => "application/zip",
        _ => return None,
    })
}

fn make_directory(path: &Path, intermediates: bool) -> Result<(), String> {
    let made = if intermediates {
        fs::create_dir_all(path)
    } else {
        fs::create_dir(path)
    };
    made.map_err(|e| failed(path, e))
}

/// A folder goes with everything in it. A link is removed as itself, never
/// through to what it points at.
fn remove(path: &Path) -> Result<(), String> {
    let kind = fs::symlink_metadata(path).map_err(|e| failed(path, e))?;
    let removed = if kind.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    removed.map_err(|e| failed(path, e))
}

/// Moves or copies `from` to `to`, and replaces what is there only once the new
/// one lies complete beside it: whatever fails before leaves both as they were.
/// Moving first to a name of its own also makes `a.txt` to `A.txt` safe, which
/// are one file on most disks of macOS and Windows.
fn relocate(from: &Path, to: &Path, moving: bool) -> Result<(), String> {
    let explain = |e| format!("{} to {}: {e}", from.display(), to.display());
    let fresh = beside(to)?;
    let renamed = if moving {
        match fs::rename(from, &fresh) {
            Ok(()) => true,
            // Another disk: a copy, and then the original goes.
            Err(e) if e.kind() == ErrorKind::CrossesDevices => false,
            Err(e) => return Err(explain(e)),
        }
    } else {
        false
    };
    let placed = if renamed {
        Ok(())
    } else if from.is_dir() && inside(to, from) {
        Err(format!("{} is inside {}", to.display(), from.display()))
    } else {
        copy(from, &fresh)
    }
    .and_then(|()| replace(&fresh, to).map_err(explain));
    if placed.is_err() {
        if renamed {
            fs::rename(&fresh, from).map_err(explain)?;
        } else {
            let _ = remove(&fresh);
        }
        return placed;
    }
    if moving && !renamed {
        remove(from)?;
    }
    Ok(())
}

/// Whether `path` would lie in `folder`. Asked of the disk, as most disks of
/// macOS and Windows take `a` and `A` for one folder.
fn inside(path: &Path, folder: &Path) -> bool {
    let parent = path.parent().and_then(|parent| parent.canonicalize().ok());
    let folder = folder.canonicalize().ok();
    matches!((parent, folder), (Some(parent), Some(folder)) if parent.starts_with(&folder))
}

/// Puts `fresh` in the place of `to`, which may exist.
fn replace(fresh: &Path, to: &Path) -> std::io::Result<()> {
    let is_dir = |path: &Path| fs::symlink_metadata(path).map(|kind| kind.is_dir());
    let Ok(old) = fs::symlink_metadata(to) else {
        return fs::rename(fresh, to);
    };
    // Windows renames and removes a read-only file, but puts nothing over it.
    let refused = cfg!(windows) && old.permissions().readonly();
    if !old.is_dir() && !refused && !is_dir(fresh)? {
        // One file takes the place of another in one step.
        return fs::rename(fresh, to);
    }
    let old = beside(to).map_err(std::io::Error::other)?;
    fs::rename(to, &old)?;
    if let Err(e) = fs::rename(fresh, to) {
        fs::rename(&old, to)?;
        return Err(e);
    }
    if let Err(e) = remove(&old) {
        log::warn!("cannot remove what was replaced: {e}");
    }
    Ok(())
}

/// A name nothing has yet, in the folder of `path`.
fn beside(path: &Path) -> Result<PathBuf, String> {
    let folder = path
        .parent()
        .ok_or_else(|| failed(path, "not a place for a file"))?;
    Ok(folder.join(format!(".rngpu-{}", unique())))
}

/// Differs between calls, and between runs of the app.
fn unique() -> String {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let nanos = since.map_or(0, |since| since.as_nanos());
    format!("{nanos:x}-{:x}-{count:x}", std::process::id())
}

/// A copy of a picked file in a folder of its own under `caches`, so that it
/// keeps its name.
pub(super) fn import(path: &Path, caches: &Path) -> Result<PathBuf, String> {
    let name = path
        .file_name()
        .ok_or_else(|| failed(path, "has no name"))?;
    let folder = caches.join("Picked").join(unique());
    make_directory(&folder, true)?;
    let target = folder.join(name);
    copy(path, &target)?;
    Ok(target)
}

/// A folder is copied with what is in it, and `to` must not exist.
fn copy(from: &Path, to: &Path) -> Result<(), String> {
    let kind = fs::symlink_metadata(from).map_err(|e| failed(from, e))?;
    if !kind.is_dir() {
        return fs::copy(from, to).map(|_| ()).map_err(|e| failed(from, e));
    }
    fs::create_dir(to).map_err(|e| failed(to, e))?;
    for entry in fs::read_dir(from).map_err(|e| failed(from, e))? {
        let entry = entry.map_err(|e| failed(from, e))?;
        copy(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

fn failed(path: &Path, error: impl Display) -> String {
    format!("{}: {error}", path.display())
}

fn path_arg(args: &[Value], index: usize) -> Result<PathBuf, String> {
    file_url::path(string_arg(args, index)?)
}

fn flag(args: &[Value], index: usize) -> bool {
    args.get(index).and_then(Value::as_bool).unwrap_or(false)
}

fn encoding_arg(args: &[Value], index: usize) -> Result<Encoding, String> {
    match string_arg(args, index)? {
        "utf8" => Ok(Encoding::Utf8),
        "base64" => Ok(Encoding::Base64),
        other => Err(format!("unknown encoding {other:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::super::Modules;
    use super::*;

    #[test]
    fn the_media_type_comes_from_the_extension() {
        assert_eq!(mime_type(Path::new("photo.JPG")), Some("image/jpeg"));
        assert_eq!(mime_type(Path::new("movie.mov")), Some("video/quicktime"));
        assert_eq!(mime_type(Path::new("notes")), None);
    }

    /// Calls `RNGPUFiles` as the library does, through the registry.
    fn call(modules: &Modules, method: &str, args: Value) -> Result<Value, String> {
        modules
            .call("RNGPUFiles", method, &args.to_string(), 0)
            .map(|answer| answer.map_or(Value::Null, |text| serde_json::from_str(&text).unwrap()))
    }

    #[test]
    fn child_names_that_leave_the_folder_are_refused() {
        let folder = file_url::of(&std::env::temp_dir());
        for name in ["", ".", "..", "a/b"] {
            assert!(resolve(&folder, Some(name)).is_err(), "{name:?}");
        }
        assert!(resolve(&folder, Some("ok.txt"))
            .unwrap()
            .ends_with("/ok.txt"));
    }

    #[test]
    fn what_is_replaced_goes_only_once_the_new_one_is_there() {
        let dir = std::env::temp_dir().join(format!("rngpu-relocate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("folder/inner")).unwrap();
        let at = |name: &str| dir.join(name);
        let put = |name: &str, text: &str| fs::write(at(name), text).unwrap();
        let text = |name: &str| fs::read_to_string(at(name)).unwrap();
        put("a", "a");
        put("b", "b");

        relocate(&at("a"), &at("b"), false).unwrap();
        assert_eq!((text("a"), text("b")), ("a".into(), "a".into()));
        put("b", "b");
        relocate(&at("b"), &at("a"), true).unwrap();
        assert_eq!(text("a"), "b");
        assert!(!at("b").exists());

        // Names that differ in case only: one file, or two where they differ.
        relocate(&at("a"), &at("A"), true).unwrap();
        assert_eq!(text("A"), "b");
        relocate(&at("A"), &at("A"), false).unwrap();
        assert_eq!(text("A"), "b");

        // What fails changes nothing.
        for moving in [true, false] {
            assert!(relocate(&at("missing"), &at("A"), moving).is_err());
            assert!(relocate(&at("A"), &at("no/folder"), moving).is_err());
            assert!(relocate(&at("folder"), &at("folder/inner/x"), moving).is_err());
            assert!(relocate(&at("folder"), &at("FOLDER/inner/x"), moving).is_err());
        }
        assert_eq!(text("A"), "b");
        assert!(at("folder/inner").is_dir());

        // A folder in the place of a file, and its own child in its place.
        put("folder/inner/c", "c");
        relocate(&at("folder"), &at("A"), true).unwrap();
        relocate(&at("A/inner"), &at("A"), true).unwrap();
        assert_eq!(text("A/c"), "c");

        // A read-only file is replaced too.
        put("d", "d");
        let mut kept = fs::metadata(at("d")).unwrap().permissions();
        kept.set_readonly(true);
        fs::set_permissions(at("d"), kept).unwrap();
        relocate(&at("A/c"), &at("d"), false).unwrap();
        assert_eq!(text("d"), "c");
        fs::remove_file(at("d")).unwrap();

        // Nothing is left beside them.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_files_module_writes_reads_copies_moves_and_removes() {
        let dir = std::env::temp_dir().join(format!("rngpu-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let modules = Modules::new();
        modules.keep_data_in(dir.clone());
        let description: Value =
            serde_json::from_str(&modules.describe("RNGPUFiles").unwrap()).unwrap();
        let documents = description["constants"]["documentDirectory"].clone();
        assert_eq!(documents, file_url::of(&dir.join("Documents")));
        assert!(dir.join("Documents").is_dir() && dir.join("Caches").is_dir());

        let ok = |method: &str, args: Value| call(&modules, method, args).unwrap();
        let child = |folder: &Value, name: &str| ok("resolve", json!([folder, name]));
        let file = child(&documents, "a b.txt");
        ok("write", json!([file, "héllo", "utf8", false]));
        assert_eq!(ok("read", json!([file, "utf8"])), "héllo");
        assert_eq!(ok("read", json!([file, "base64"])), "aMOpbGxv");
        assert_eq!(ok("read", json!([file, "utf8", 3, 2])), "ll");
        ok("write", json!([file, "IQ==", "base64", true]));
        assert_eq!(ok("read", json!([file, "utf8"])), "héllo!");
        assert_eq!(ok("stat", json!([file]))["size"], 7);
        assert_eq!(ok("stat", json!([file]))["isDirectory"], false);
        assert!(call(&modules, "write", json!([file, "!!", "base64", false])).is_err());

        let folder = child(&documents, "sub");
        ok("makeDirectory", json!([folder, false]));
        assert!(call(&modules, "makeDirectory", json!([folder, false])).is_err());
        ok("copy", json!([file, child(&folder, "copy.txt")]));
        let twin = child(&documents, "twin");
        ok("copy", json!([folder, twin]));
        assert_eq!(
            ok("read", json!([child(&twin, "copy.txt"), "utf8"])),
            "héllo!"
        );
        assert!(ok("stat", json!([twin]))["size"].is_null());

        let names: Vec<String> = ok("list", json!([documents]))
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["name"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(names, ["a b.txt", "sub", "twin"]);

        ok(
            "move",
            json!([child(&folder, "copy.txt"), child(&documents, "moved.txt")]),
        );
        assert!(ok("stat", json!([child(&folder, "copy.txt")])).is_null());
        assert!(ok("stat", json!([child(&documents, "moved.txt")])).is_object());

        ok("remove", json!([folder]));
        assert!(ok("stat", json!([folder])).is_null());
        assert!(call(&modules, "read", json!([folder, "utf8"])).is_err());
        assert!(call(&modules, "remove", json!([folder])).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
