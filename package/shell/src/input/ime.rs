//! Input methods (Japanese, Chinese, Korean, dead keys): what they compose
//! goes to the focused TextInput, which shows it underlined, and what they
//! commit is inserted as if it had been typed.

use winit::event::Ime;

use crate::fabric::{FabricHost, TextEvent};
use crate::hermes::JsRuntime;

use super::keyboard::insert_text;

pub(crate) fn handle_ime(fabric: &FabricHost, rt: &JsRuntime, event: &Ime) {
    let Some(tag) = fabric.state.borrow().focused() else {
        return;
    };
    match event {
        Ime::Enabled => {}
        Ime::Preedit(text, cursor) => fabric.state.borrow_mut().compose(tag, text, *cursor),
        Ime::Commit(text) => {
            insert_text(fabric, rt, text);
        }
        // The input source changed: what the user saw stays.
        Ime::Disabled => {
            finish_composing(fabric, rt);
        }
    }
}

/// Takes what is being composed into the focused input as it stands: the
/// focus or the caret is about to move. False when nothing is.
pub(crate) fn finish_composing(fabric: &FabricHost, rt: &JsRuntime) -> bool {
    let (tag, text) = {
        let mut state = fabric.state.borrow_mut();
        let Some(tag) = state.focused().filter(|tag| state.is_composing(*tag)) else {
            return false;
        };
        (tag, state.finish_composing(tag))
    };
    if let Some(text) = text {
        fabric.dispatch_text(tag, TextEvent::Change, &text);
        rt.finish_turn();
    }
    true
}
