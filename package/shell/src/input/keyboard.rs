//! Keyboard handling on the retained tree: key events for JavaScript, and what
//! a key does unless a handler prevented it: Tab traversal, Enter/Space
//! activation, scroll keys, and key edits routed to the focused TextInput.

use crate::fabric::{FabricHost, SubmitBehavior, TextEvent, ROOT_TAG};
use crate::hermes::JsRuntime;
use crate::input::keys::Key;

use super::focus::release_covered_focus;
use super::winit_events::{key_event, key_events, KeyInput};
use super::{activate, focus_step, hit_of, scroll_node_smooth, set_focus, top_layer};

/// A key pressed or released: its event for JavaScript, then what a press does
/// by itself unless a handler prevented it. The event is for the focused node,
/// else for the outermost view of what is on top.
pub(crate) fn handle_key_input(
    fabric: &FabricHost,
    rt: &JsRuntime,
    hits: &[crate::scene::HitRect],
    input: &KeyInput,
) {
    let target = {
        let state = fabric.state.borrow();
        let modal = || hits.iter().rfind(|h| h.modal).map(|h| h.id as i32);
        let outermost = || state.nodes.get(&ROOT_TAG)?.children.first().copied();
        state.focused().or_else(modal).or_else(outermost)
    };
    let event = key_event(input).to_string();
    let prevented = target.is_some_and(|tag| fabric.dispatch_key(tag, input.down, &event));
    if prevented || !input.down {
        return;
    }
    let shortcuts = crate::platform::SHORTCUTS;
    for key in key_events(&input.logical, input.text.as_deref(), input.mods, shortcuts) {
        if !handle_nav_key(fabric, rt, hits, &key) {
            handle_key(fabric, rt, &key);
        }
    }
}

/// Keyboard scroll step (logical px) for one arrow press; PageUp/Down
/// move by the viewport, Home/End by everything.
pub(super) const KEY_SCROLL_STEP: f32 = 40.0;

/// The scroll delta (logical px) a navigation key asks for, given the
/// scrolled viewport's height. None for keys that do not scroll.
pub(super) fn key_scroll_delta(key: &Key, viewport: f32) -> Option<(f32, f32)> {
    Some(match key {
        Key::Up => (0.0, -KEY_SCROLL_STEP),
        Key::Down => (0.0, KEY_SCROLL_STEP),
        Key::Left => (-KEY_SCROLL_STEP, 0.0),
        Key::Right => (KEY_SCROLL_STEP, 0.0),
        Key::PageUp => (0.0, -viewport),
        Key::PageDown => (0.0, viewport),
        Key::Home | Key::TextStart => (0.0, -f32::MAX / 4.0),
        Key::End | Key::TextEnd => (0.0, f32::MAX / 4.0),
        _ => return None,
    })
}

/// Keyboard navigation shared by every runner: Tab/Shift-Tab traverse
/// focus, Enter/Space activate the focused Pressable (a synthetic
/// press at its center, through the same touch path a click uses),
/// and arrows/PageUp/PageDown/Home/End scroll the focused ScrollView,
/// else the nearest scrollable ancestor of the focused node, else the
/// first ScrollView on screen. Outside a TextInput, select all and copy
/// act on the selectable text last clicked. Returns true when the key was consumed;
/// text keys and keys aimed at a focused TextInput fall through to
/// `handle_key`. Webview focus is runner-owned and handled before this.
fn handle_nav_key(
    fabric: &FabricHost,
    rt: &JsRuntime,
    hits: &[crate::scene::HitRect],
    key: &Key,
) -> bool {
    release_covered_focus(fabric, rt, hits);
    let hits = top_layer(hits);
    let focused = fabric.state.borrow().focused();
    let focused_is_input = focused
        .map(|t| fabric.state.borrow().input_text(t).is_some())
        .unwrap_or(false);
    match key {
        Key::Tab | Key::BackTab => {
            let next = focus_step(hits, focused, *key == Key::Tab);
            set_focus(fabric, rt, next);
            true
        }
        // A modal decides itself whether to close (`onRequestClose`).
        Key::Escape => {
            let Some(modal) = hits.iter().rfind(|h| h.modal) else {
                return false;
            };
            fabric.dispatch_component_event(modal.id as i32, "requestClose", "{}");
            rt.finish_turn();
            true
        }
        Key::Enter | Key::Char(' ') if !focused_is_input => {
            focused.is_some_and(|tag| activate(fabric, rt, hits, tag))
        }
        Key::Up
        | Key::Down
        | Key::Left
        | Key::Right
        | Key::PageUp
        | Key::PageDown
        | Key::Home
        | Key::End
        | Key::TextStart
        | Key::TextEnd
            if !focused_is_input =>
        {
            let target = focused
                .and_then(|t| fabric.state.borrow().scroll_container(t))
                .or_else(|| hits.iter().find(|h| h.scroll).map(|h| h.id as i32));
            let Some(tag) = target else {
                return false;
            };
            let viewport = hit_of(hits, tag)
                .map(|h| h.rect[3])
                .unwrap_or(KEY_SCROLL_STEP);
            let Some((dx, dy)) = key_scroll_delta(key, viewport) else {
                return false;
            };
            scroll_node_smooth(fabric, tag, dx, dy);
            true
        }
        Key::SelectAll if !focused_is_input => fabric.state.borrow_mut().select_all_text(),
        Key::Copy if !focused_is_input => {
            let selected = fabric.state.borrow().selected_text();
            if let Some(text) = &selected {
                rt.modules().clipboard.set_text(text);
            }
            selected.is_some()
        }
        _ => false,
    }
}

/// Route a key that `handle_nav_key` left to the focused node: Escape
/// drops the focus, everything else edits a focused TextInput, whose value
/// changes reach JS as onChange. Returns true when the key was consumed.
fn handle_key(fabric: &FabricHost, rt: &JsRuntime, key: &Key) -> bool {
    let Some(tag) = fabric.state.borrow().focused() else {
        return false;
    };
    // What onKeyPress reports on iOS: typed characters and these two.
    let pressed = match key {
        Key::Char(c) => Some(c.to_string()),
        Key::Enter => Some("Enter".into()),
        Key::Backspace => Some("Backspace".into()),
        _ => None,
    };
    if let Some(key) = pressed.filter(|_| fabric.state.borrow().input_text(tag).is_some()) {
        let event = serde_json::json!({ "key": key }).to_string();
        fabric.dispatch_component_event(tag, "keyPress", &event);
    }
    match key {
        Key::Escape => set_focus(fabric, rt, None),
        Key::Enter => {
            let submit = fabric.state.borrow().input_submit(tag);
            let Some(submit) = submit else {
                return false;
            };
            if submit == SubmitBehavior::Newline {
                return insert_text(fabric, rt, "\n");
            }
            let text = fabric.state.borrow().input_text(tag).unwrap_or_default();
            fabric.dispatch_text(tag, TextEvent::Submit, &text);
            rt.finish_turn();
            if submit == SubmitBehavior::BlurAndSubmit {
                set_focus(fabric, rt, None);
            }
        }
        Key::Paste => {
            if let Some(text) = rt.modules().clipboard.text() {
                insert_text(fabric, rt, &text);
            }
        }
        _ => {
            let edit = fabric.state.borrow_mut().edit_input(tag, key);
            let Some(edit) = edit else {
                return false;
            };
            if let Some(copy) = edit.copy {
                rt.modules().clipboard.set_text(&copy);
            }
            if let Some(text) = edit.text {
                fabric.dispatch_text(tag, TextEvent::Change, &text);
                rt.finish_turn();
            }
        }
    }
    true
}

/// Insert text at the focused input's caret (a paste, or a new line).
pub(crate) fn insert_text(fabric: &FabricHost, rt: &JsRuntime, text: &str) -> bool {
    let Some(tag) = fabric.state.borrow().focused() else {
        return false;
    };
    let edited = fabric.state.borrow_mut().insert_input_text(tag, text);
    match edited {
        Some(text) => {
            fabric.dispatch_text(tag, TextEvent::Change, &text);
            rt.finish_turn();
            true
        }
        None => false,
    }
}
