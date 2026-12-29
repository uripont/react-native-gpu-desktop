//! `RNGPUFileDialog`: the system's own open and save dialogs
//! (package/js/fileDialog.ts). `open` answers the files the user picked and
//! `save` the URL of the path they chose. Both answer null when the dialog
//! is cancelled. The picker libraries ask for copies, as phones give them, so
//! that an app which cleans up after itself never deletes the user's file.

use std::cell::RefCell;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use rfd::{AsyncFileDialog, FileHandle};
use serde::Deserialize;
use serde_json::{json, Value};
use winit::window::Window;

use super::{files, Module, Promise};
use crate::file_url;

/// The window the dialogs belong to. A headless run has none, so its dialogs
/// answer null at once, as cancelled ones do.
#[derive(Default)]
pub(crate) struct Dialogs {
    window: RefCell<Option<Arc<Window>>>,
}

impl Dialogs {
    pub(super) fn show_over(&self, window: Arc<Window>) {
        *self.window.borrow_mut() = Some(window);
    }

    /// A dialog over the window, or `None` without one.
    fn dialog(&self, options: &Options) -> Option<AsyncFileDialog> {
        let mut dialog = AsyncFileDialog::new().set_parent(self.window.borrow().as_ref()?);
        if let Some(title) = &options.title {
            dialog = dialog.set_title(title);
        }
        if let Some(name) = &options.name {
            dialog = dialog.set_file_name(name);
        }
        if !options.extensions.is_empty() {
            // One filter, since Windows applies one at a time.
            dialog = dialog.add_filter(options.extensions.join(", "), &options.extensions);
        }
        Some(dialog)
    }
}

/// The argument of both methods.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Options {
    title: Option<String>,
    /// The extensions to choose from, without dots; none for every file.
    extensions: Vec<String>,
    /// Of `open`: more than one file.
    multiple: bool,
    /// Of `open`: folders instead of files.
    directory: bool,
    /// Of `open`: answer copies in the app's cache folder.
    copy: bool,
    /// Of `save`: the name the file starts with.
    name: Option<String>,
}

impl Options {
    fn from_args(args: &[Value]) -> Result<Self, String> {
        match args.first() {
            Some(value) => serde_json::from_value(value.clone()).map_err(|e| e.to_string()),
            None => Ok(Self::default()),
        }
    }
}

/// `data_dir` holds the cache folder that copies go to.
pub(super) fn module(dialogs: &Rc<Dialogs>, data_dir: Option<PathBuf>) -> Module {
    let caches = data_dir.map(|dir| dir.join("Caches"));
    let method = |start: fn(AsyncFileDialog, &Options, Option<PathBuf>, Promise)| {
        let (dialogs, caches) = (dialogs.clone(), caches.clone());
        move |args: &[Value], promise: Promise| match Options::from_args(args) {
            Ok(options) => match dialogs.dialog(&options) {
                Some(dialog) => start(dialog, &options, caches.clone(), promise),
                None => promise.resolve(Value::Null),
            },
            Err(e) => promise.reject(e),
        }
    };
    Module::new()
        .promise("open", method(open))
        .promise("save", method(save))
}

fn open(dialog: AsyncFileDialog, options: &Options, caches: Option<PathBuf>, promise: Promise) {
    let copy = options.copy;
    let one = |handle: Option<FileHandle>| handle.map(|handle| vec![handle]);
    let picked = move |handles: Option<Vec<FileHandle>>| {
        let Some(handles) = handles else {
            return Ok(Value::Null);
        };
        let files = handles.iter().map(|handle| {
            let mut file = describe(handle.path());
            if copy {
                let caches = caches.as_deref().ok_or("the app has no cache folder")?;
                file["uri"] = file_url::of(&files::import(handle.path(), caches)?).into();
            }
            Ok(file)
        });
        files.collect()
    };
    match (options.directory, options.multiple) {
        (false, false) => answer(dialog.pick_file(), promise, move |h| picked(one(h))),
        (false, true) => answer(dialog.pick_files(), promise, picked),
        (true, false) => answer(dialog.pick_folder(), promise, move |h| picked(one(h))),
        (true, true) => answer(dialog.pick_folders(), promise, picked),
    }
}

fn save(dialog: AsyncFileDialog, _: &Options, _: Option<PathBuf>, promise: Promise) {
    answer(dialog.save_file(), promise, |handle| {
        Ok(handle.map_or(Value::Null, |handle| file_url::of(handle.path()).into()))
    });
}

/// Waits for the user on a thread of its own, and settles the promise from
/// there. The dialog itself was opened by the caller, on the main thread, as
/// macOS needs it.
fn answer<T: Send + 'static>(
    chosen: impl Future<Output = T> + Send + 'static,
    promise: Promise,
    reply: impl FnOnce(T) -> Result<Value, String> + Send + 'static,
) {
    std::thread::spawn(move || {
        promise.settle(reply(pollster::block_on(chosen)));
    });
}

/// A picked file, or a folder, which has no size.
fn describe(path: &Path) -> Value {
    let stat = files::stat(path).unwrap_or(Value::Null);
    json!({
        "uri": file_url::of(path),
        "name": path.file_name().map(|name| name.to_string_lossy()),
        "size": stat["size"],
        "lastModified": stat["modified"],
        "mimeType": files::mime_type(path),
    })
}

#[cfg(test)]
mod tests {
    use super::super::{Message, Modules};
    use super::*;

    #[test]
    fn the_options_default_when_missing() {
        let none = Options::from_args(&[]).unwrap();
        assert!(!none.multiple && !none.directory && none.extensions.is_empty());
        let some = Options::from_args(&[json!({ "multiple": true, "extensions": ["png"] })]);
        let some = some.unwrap();
        assert!(some.multiple && some.title.is_none());
        assert_eq!(some.extensions, ["png"]);
        assert!(Options::from_args(&[json!({ "multiple": "yes" })]).is_err());
    }

    #[test]
    fn a_picked_file_is_described() {
        let file = std::env::temp_dir().join(format!("rngpu picked {}.txt", std::process::id()));
        std::fs::write(&file, b"hello").unwrap();
        let picked = describe(&file);
        std::fs::remove_file(&file).unwrap();
        assert_eq!(picked["size"], 5);
        assert_eq!(picked["mimeType"], "text/plain");
        assert_eq!(picked["name"], file.file_name().unwrap().to_str().unwrap());
        assert_eq!(picked["uri"], file_url::of(&file));
        assert!(picked["lastModified"].is_u64());
    }

    #[test]
    fn a_copy_keeps_the_name_and_the_original() {
        let dir = std::env::temp_dir().join(format!("rngpu-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("photo.jpg");
        std::fs::write(&file, b"photo").unwrap();
        let copies = [(); 2].map(|()| files::import(&file, &dir.join("Caches")).unwrap());
        assert_ne!(copies[0], copies[1]);
        for copy in copies {
            assert_eq!(copy.file_name(), file.file_name());
            std::fs::remove_file(copy).unwrap();
        }
        assert_eq!(std::fs::read(&file).unwrap(), b"photo");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_headless_run_answers_null_and_shows_no_dialog() {
        let modules = Modules::new();
        for method in ["open", "save"] {
            modules
                .call("RNGPUFileDialog", method, r#"[{"name":"a.txt"}]"#, 1)
                .unwrap();
            assert!(matches!(
                modules.next_message(),
                Some(Message::Settle {
                    result: Ok(Value::Null),
                    ..
                })
            ));
        }
    }
}
