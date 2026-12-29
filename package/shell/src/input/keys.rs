//! Keyboard input vocabulary the windowed app translates winit key
//! events into (see `winit_events`); the rest of `input` never sees winit.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Char(char),
    Enter,
    Backspace,
    Escape,
    /// Focus traversal: next / previous focusable (Tab / Shift-Tab).
    Tab,
    BackTab,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    /// Forward delete (the Delete key; Backspace is the other one).
    Delete,
    /// Selection-extending moves (Shift plus the arrow/Home/End).
    SelectLeft,
    SelectRight,
    SelectUp,
    SelectDown,
    SelectHome,
    SelectEnd,
    /// Moves by word: Option+arrows on macOS, Ctrl+arrows elsewhere.
    WordLeft,
    WordRight,
    SelectWordLeft,
    SelectWordRight,
    /// The start and end of the whole text: Cmd+Up/Down on macOS, Ctrl+Home/End
    /// elsewhere.
    TextStart,
    TextEnd,
    SelectTextStart,
    SelectTextEnd,
    /// Deletions by word (Option or Ctrl with Backspace/Delete) and from the
    /// caret back to its line's start (Cmd+Backspace on macOS).
    DeleteWordBack,
    DeleteWordForward,
    DeleteToLineStart,
    /// Editing commands: Cmd/Ctrl+A, C, X, V. Paste carries no text:
    /// the runner reads its clipboard and inserts through
    /// `insert_text`.
    SelectAll,
    Copy,
    Cut,
    Paste,
    /// Cmd/Ctrl+Z and Shift+Cmd/Ctrl+Z (or Ctrl+Y off macOS).
    Undo,
    Redo,
}
