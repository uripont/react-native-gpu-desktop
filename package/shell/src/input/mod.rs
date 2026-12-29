//! Input: what happens to the retained tree when the user acts. winit
//! events are translated here (`winit_events`) and then routed as pointer
//! motion, focus changes, hit-test activation, wheel and key scrolling,
//! and TextInput edits. Hover tracking and the touch lifecycle are React
//! Native's own C++; this module only decides which node an event targets.
//!
//! Submodules: `keys` (key vocabulary), `winit_events` (winit to that
//! vocabulary, by the system's shortcuts), `focus`, `hit`, `pointer` (the
//! mouse and its clicks), `wheel`, `keyboard`, `ime` (input methods), plus
//! the state those act on: `scroll` (ScrollView offsets and smooth
//! scrolling), `text_edit` (TextInput value, caret and selection),
//! `text_select` (what the mouse selects, there and in selectable text),
//! `caret` (where the caret sits in the laid-out text), `history` (undo and
//! redo) and `words` (word boundaries).

mod caret;
mod focus;
mod history;
mod hit;
mod ime;
mod keyboard;
pub(crate) mod keys;
mod pointer;
mod scroll;
mod text_edit;
mod text_select;
mod wheel;
mod winit_events;
mod words;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_edit_tests;
#[cfg(test)]
mod text_select_tests;

pub(crate) use caret::{CaretGeometry, CARET_WIDTH};
pub(crate) use focus::{focus_step, set_focus};
pub(crate) use hit::{activate, activate_widget, hit_at, hit_of, rect_contains, top_layer};
pub(crate) use ime::{finish_composing, handle_ime};
pub(crate) use keyboard::handle_key_input;
pub(crate) use pointer::{click, pointer_left, pointer_moved, ClickCount, Press};
pub(crate) use scroll::ScrollEvent;
pub use text_edit::InputState;
pub(crate) use text_edit::{InputView, SelectUnit};
pub(crate) use text_select::{TextDrag, TextSelection};
pub(crate) use wheel::{handle_wheel, scroll_node_smooth};
pub(crate) use winit_events::{cursor_icon, wheel_delta, KeyInput, Shortcuts};

#[cfg(test)]
use keyboard::key_scroll_delta;
