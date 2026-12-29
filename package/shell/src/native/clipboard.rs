//! The clipboard, for the text fields' commands and for JavaScript: React
//! Native's own `Clipboard` module and the `RNCClipboard` that
//! @react-native-clipboard/clipboard asks for.

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::{json, Value};

use super::{string_arg, Module};

/// Text only. In a window it is the system's; a headless run has one of its
/// own, so it neither reads nor replaces what the user copied.
pub(crate) struct Clipboard(RefCell<Backend>);

enum Backend {
    Own(String),
    /// Opened on first use, and kept: on X11 and Wayland the object serves
    /// what was copied for as long as it lives.
    System(Option<arboard::Clipboard>),
}

impl Default for Clipboard {
    fn default() -> Self {
        Self(RefCell::new(Backend::Own(String::new())))
    }
}

impl Clipboard {
    pub(super) fn use_system(&self) {
        *self.0.borrow_mut() = Backend::System(None);
    }

    pub(crate) fn text(&self) -> Option<String> {
        match &mut *self.0.borrow_mut() {
            Backend::Own(text) => Some(text.clone()),
            // An empty clipboard, or one without text, is normal.
            Backend::System(system) => open(system)?
                .get_text()
                .inspect_err(|e| log::debug!("the clipboard gave no text: {e}"))
                .ok(),
        }
        .filter(|text| !text.is_empty())
    }

    pub(crate) fn set_text(&self, text: &str) {
        match &mut *self.0.borrow_mut() {
            Backend::Own(own) => *own = text.into(),
            Backend::System(system) => {
                let Some(system) = open(system) else { return };
                if let Err(e) = system.set_text(text) {
                    log::warn!("cannot copy to the clipboard: {e}");
                }
            }
        }
    }
}

/// Opening is tried again on each use after a failure.
fn open(system: &mut Option<arboard::Clipboard>) -> Option<&mut arboard::Clipboard> {
    if system.is_none() {
        *system = arboard::Clipboard::new()
            .inspect_err(|e| log::warn!("no clipboard: {e}"))
            .ok();
    }
    system.as_mut()
}

pub(super) fn module(clipboard: &Rc<Clipboard>) -> Module {
    let text = {
        let clipboard = clipboard.clone();
        move || clipboard.text().unwrap_or_default()
    };
    let set = |f: fn(&[Value]) -> Result<String, String>| {
        let clipboard = clipboard.clone();
        move |args: &[Value]| {
            clipboard.set_text(&f(args)?);
            Ok(Value::Null)
        }
    };
    let has = |f: fn(&str) -> bool| {
        let text = text.clone();
        move |_: &[Value], promise: super::Promise| promise.resolve(f(&text()))
    };
    let (string, strings) = (text.clone(), text.clone());
    let mut module = Module::new()
        .promise("getString", move |_, promise| promise.resolve(string()))
        .promise("getStrings", move |_, promise| {
            promise.resolve(json!([strings()]));
        })
        .method(
            "setString",
            set(|args| string_arg(args, 0).map(str::to_owned)),
        )
        .method(
            "setStrings",
            set(|args| {
                let lines = args.first().and_then(Value::as_array);
                let lines = lines.ok_or("argument 0 must be an array of strings")?;
                let lines: Vec<&str> = lines.iter().filter_map(Value::as_str).collect();
                Ok(lines.join("\n"))
            }),
        )
        .promise("hasString", has(|text| !text.is_empty()))
        .promise("hasNumber", has(|text| text.trim().parse::<f64>().is_ok()))
        .promise("hasURL", has(is_web_url))
        .promise("hasWebURL", has(is_web_url))
        .promise("hasImage", |_, promise| promise.resolve(false))
        // Nothing reports that another program copied something.
        .method("setListener", |_| Ok(Value::Null))
        .method("removeListener", |_| Ok(Value::Null));
    for name in ["getImage", "getImagePNG", "getImageJPG", "setImage"] {
        module = module.promise(name, |_, promise| {
            promise.reject("only text can be copied and pasted");
        });
    }
    module
}

fn is_web_url(text: &str) -> bool {
    let text = text.trim();
    let rest = ["https://", "http://"]
        .iter()
        .find_map(|scheme| text.strip_prefix(scheme));
    rest.is_some_and(|rest| !rest.is_empty() && !rest.contains(char::is_whitespace))
}

#[cfg(test)]
mod tests {
    use super::super::{Message, Modules};
    use super::*;

    #[test]
    fn a_headless_run_copies_and_pastes_through_a_clipboard_of_its_own() {
        let modules = Modules::new();
        let answer = |method, args| {
            modules.call("RNCClipboard", method, args, 1).unwrap();
            match modules.next_message() {
                Some(Message::Settle { result, .. }) => result.unwrap(),
                _ => Value::Null,
            }
        };
        assert_eq!(answer("hasString", "[]"), false);
        assert_eq!(
            answer("setString", r#"["https://example.com"]"#),
            Value::Null
        );
        assert_eq!(answer("getString", "[]"), "https://example.com");
        assert_eq!(answer("hasURL", "[]"), true);
        assert_eq!(answer("setStrings", r#"[["1","2"]]"#), Value::Null);
        // The text fields' commands share it.
        assert_eq!(modules.clipboard.text().as_deref(), Some("1\n2"));
        assert_eq!(answer("hasNumber", "[]"), false);
    }
}
