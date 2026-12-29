//! `RNGPUFonts`: fonts an app loads while it runs, each under the
//! `fontFamily` the app gives it. The fonts it ships with need no loading.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use serde_json::json;

use super::{string_arg, Host, Message, Module, Promise};
use crate::paint::images::{fetch, is_remote, load_bytes};
use crate::scene::ImageSource;

type Add = Box<dyn Fn(&str, Vec<u8>) -> Result<(), String>>;

#[derive(Default)]
pub(crate) struct Fonts {
    names: RefCell<Vec<String>>,
    /// Hands a font file to the text engine. The Fabric host sets it.
    add: RefCell<Option<Add>>,
}

impl Fonts {
    pub(crate) fn on_add(&self, add: impl Fn(&str, Vec<u8>) -> Result<(), String> + 'static) {
        *self.add.borrow_mut() = Some(Box::new(add));
    }

    /// The bytes of a font arrived: text can use it before JavaScript
    /// hears that it is there.
    pub(crate) fn add(&self, name: String, bytes: Vec<u8>) -> Result<(), String> {
        if let Some(add) = &*self.add.borrow() {
            add(&name, bytes).map_err(|e| format!("cannot load the font {name:?}: {e}"))?;
        }
        self.names.borrow_mut().push(name);
        Ok(())
    }
}

pub(super) fn module(fonts: &Rc<Fonts>, host: &Host) -> Module {
    let (fonts, host) = (fonts.clone(), host.clone());
    Module::new()
        .method("loaded", move |_| Ok(json!(*fonts.names.borrow())))
        .promise("load", move |args, promise| {
            let (name, uri) = match (string_arg(args, 0), string_arg(args, 1)) {
                (Ok(name), Ok(uri)) => (name.to_owned(), uri),
                (Err(e), _) | (_, Err(e)) => return promise.reject(e),
            };
            if is_remote(uri) {
                let host = host.clone();
                fetch(Arc::new(ImageSource::plain(uri)), move |bytes| {
                    arrived(&host, name, bytes.map(|bytes| bytes.to_vec()), promise);
                });
            } else {
                arrived(&host, name, load_bytes(uri), promise);
            }
        })
}

fn arrived(host: &Host, name: String, bytes: Result<Vec<u8>, String>, promise: Promise) {
    match bytes {
        Ok(bytes) => host.send(Message::Font {
            name,
            bytes,
            promise,
        }),
        Err(e) => promise.reject(e),
    }
}
