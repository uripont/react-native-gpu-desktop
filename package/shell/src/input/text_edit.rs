//! TextInput state and editing: the value with its caret and selection,
//! key-driven edits (caret moves, selection, insertion, deletion,
//! clipboard commands, undo and redo) and paste.
//!
//! The host owns the value, as the mobile platforms' native fields do: an
//! edit applies here at once, then onChange tells JS. A controlled input
//! answers with a new `value` prop, or, to refuse the edit, with RN's
//! `setTextAndSelection` command.

use unicode_segmentation::UnicodeSegmentation;

use crate::fabric::{argb_to_color, FabricState, MutInput, MutText, SubmitBehavior};
use crate::input::caret::{caret_geometry, CaretGeometry, InputLines};
use crate::input::history::{Change, History};
use crate::input::keys::Key;
use crate::input::words;
use crate::paint::color::Color;
use crate::text::{Paragraph, TextRun, TextStyle};

/// What a double or triple click selects.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SelectUnit {
    Word,
    Line,
}

/// What a secure field paints for each character.
const BULLET: char = '•';
/// Placeholder color when the app sets none (ARGB).
const PLACEHOLDER_ARGB: u32 = 0xff8b_93a3;

/// What an input method is composing (Japanese, Chinese, a dead key's
/// accent): shown underlined where it will go, and part of the value, with
/// its onChange, only once it is committed.
#[derive(Clone)]
struct Composing {
    text: String,
    /// The part the input method points out, or its caret when empty, as
    /// byte offsets into `text`.
    cursor: (usize, usize),
}

/// Retained TextInput state. The shaped block in `FNode.text` is derived
/// from it (`FabricState::shape_input`).
#[derive(Clone, Default)]
pub struct InputState {
    /// The current value.
    pub raw: String,
    /// The value's attribute runs (a field is at most one run), so the
    /// caret measurement shapes the same text as the painted block.
    pub runs: Vec<TextRun>,
    pub font_size: f32,
    pub font_weight: u16,
    pub line_height: f32,
    pub argb: u32,
    /// Alignment (a field has no line limit of its own).
    paragraph: Paragraph,
    /// Caret position as a byte index into `raw` (always on a char
    /// boundary). Render-side state, kept across prop updates.
    pub caret: usize,
    /// Selection anchor (byte index) while a selection exists; the
    /// selection is the range between it and the caret.
    pub anchor: Option<usize>,
    /// How far the text has moved up and left: to keep the caret in view,
    /// or by the wheel in a multiline field.
    scroll: [f32; 2],
    /// The caret position and box size the text last followed. The caret
    /// is brought into view when either changes, not on every frame, so a
    /// wheel scroll is not undone.
    followed: Option<((f32, f32), [f32; 2])>,
    /// Text an input method is still composing.
    composing: Option<Composing>,
    /// The props that are not text attributes.
    pub props: MutInput,
    /// The value the last props carried: a prop update that repeats it
    /// says nothing new, so it leaves an uncontrolled edit alone.
    prop_value: String,
    /// Edits made here so far, the count onChange reports as eventCount.
    edits: i32,
    /// The steps undo and redo move through.
    history: History,
}

impl InputState {
    /// The state for a TextInput's props, carrying over what the host owns
    /// from `prev`.
    pub(crate) fn from_props(
        props: &MutInput,
        text: Option<&MutText>,
        prev: Option<InputState>,
    ) -> Self {
        let prop_value = text.map(|t| t.content.clone()).unwrap_or_default();
        let created = prev.is_none();
        let prev = prev.unwrap_or_default();
        // A value rendered before JS saw the latest edit is out of date.
        let adopt = created || (prop_value != prev.prop_value && props.event_count >= prev.edits);
        let mut state = InputState {
            raw: prev.raw,
            runs: text.map(|t| t.runs.clone()).unwrap_or_default(),
            font_size: text.map_or(14.0, |t| t.size),
            font_weight: text.map_or(400, |t| t.weight),
            line_height: text.map_or(0.0, |t| t.line_height),
            argb: text.map_or(0xff00_0000, |t| t.argb),
            paragraph: Paragraph {
                one_line: !props.multiline,
                ..text.map(|t| t.paragraph).unwrap_or_default()
            },
            caret: 0,
            anchor: None,
            scroll: prev.scroll,
            followed: prev.followed,
            composing: prev.composing.filter(|_| props.editable),
            props: props.clone(),
            prop_value: prop_value.clone(),
            edits: prev.edits,
            history: prev.history,
        };
        state.caret = prev.caret;
        state.anchor = prev.anchor;
        if adopt {
            state.set_value(&prop_value);
        }
        state
    }

    /// Selected byte range, ordered, when non-empty.
    pub fn selection(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        if a == self.caret {
            return None;
        }
        Some((a.min(self.caret), a.max(self.caret)))
    }

    /// The bytes an insertion replaces: the selection, or none at the
    /// caret.
    fn insertion(&self) -> (usize, usize) {
        self.selection().unwrap_or((self.caret, self.caret))
    }

    /// The value as painted: bullets for a secure field, and in any other
    /// what is being composed.
    pub(crate) fn shown_value(&self) -> String {
        if self.props.secure {
            return self.raw.graphemes(true).map(|_| BULLET).collect();
        }
        let mut shown = self.raw.clone();
        if let Some(composing) = &self.composing {
            let (start, end) = self.insertion();
            shown.replace_range(start..end, &composing.text);
        }
        shown
    }

    /// The caret and the marked range, as byte indices into `shown_value`.
    fn shown_caret(&self) -> (usize, Option<(usize, usize)>) {
        if let Some(composing) = self.composing.as_ref().filter(|_| !self.props.secure) {
            let start = self.insertion().0;
            let (from, to) = composing.cursor;
            return (
                start + to,
                (from < to).then_some((start + from, start + to)),
            );
        }
        let marked = self
            .selection()
            .map(|(start, end)| (self.shown_index(start), self.shown_index(end)));
        (self.shown_index(self.caret), marked)
    }

    fn shows_placeholder(&self) -> bool {
        self.raw.is_empty() && self.composing.is_none() && !self.props.placeholder.is_empty()
    }

    /// Byte index into `shown_value` for a byte index into `raw`.
    pub(crate) fn shown_index(&self, raw_index: usize) -> usize {
        if self.props.secure {
            self.raw[..raw_index].graphemes(true).count() * BULLET.len_utf8()
        } else {
            raw_index
        }
    }

    /// Byte index into `raw` for a byte index into `shown_value`.
    pub(crate) fn raw_index(&self, shown_index: usize) -> usize {
        if self.props.secure {
            self.raw
                .grapheme_indices(true)
                .nth(shown_index / BULLET.len_utf8())
                .map_or(self.raw.len(), |(i, _)| i)
        } else {
            clamp_boundary(&self.raw, shown_index)
        }
    }

    pub(crate) fn style(&self, argb: u32) -> TextStyle {
        TextStyle {
            font_size: self.font_size,
            weight: self.font_weight,
            line_height: (self.line_height > 0.0).then_some(self.line_height),
            color: argb_to_color(argb).unwrap_or(Color([0.0, 0.0, 0.0, 1.0])),
            paragraph: self.paragraph,
            fit: None,
        }
    }

    /// The value's runs, stretched over `shown` (edits change its length
    /// before JS sends new runs). What is being composed is underlined.
    pub(crate) fn shown_runs(&self, shown: &str) -> Vec<TextRun> {
        let run = self.runs.first().copied();
        let Some(composing) = self.composing.as_ref().filter(|_| !self.props.secure) else {
            return run
                .map(|run| TextRun {
                    at: 0,
                    len: shown.len(),
                    ..run
                })
                .into_iter()
                .collect();
        };
        let run = run.unwrap_or(TextRun {
            size: self.font_size,
            weight: self.font_weight,
            argb: self.argb,
            ..TextRun::default()
        });
        let start = self.insertion().0;
        let end = start + composing.text.len();
        let part = |at: usize, end: usize, deco| TextRun {
            at,
            len: end - at,
            deco,
            ..run
        };
        [
            part(0, start, run.deco),
            part(start, end, run.deco | 1),
            part(end, shown.len(), run.deco),
        ]
        .into_iter()
        .filter(|part| part.len > 0)
        .collect()
    }

    /// Replace the bytes `range` with `text`, as far as maxLength allows,
    /// and leave the caret after it. `change` says what kind of edit this
    /// is, for undo.
    fn replace(&mut self, range: (usize, usize), text: &str, change: Change) {
        let mut text = if self.props.multiline {
            text.to_string()
        } else {
            text.replace(['\r', '\n'], "")
        };
        if let Some(max) = self.props.max_length {
            let kept =
                self.raw.encode_utf16().count() - self.raw[range.0..range.1].encode_utf16().count();
            let room = max.saturating_sub(kept);
            let mut used = 0;
            let fits: usize = text
                .graphemes(true)
                .take_while(|g| {
                    used += g.encode_utf16().count();
                    used <= room
                })
                .map(str::len)
                .sum();
            text.truncate(fits);
        }
        // Secure fields keep no history, so nothing they hold can be undone.
        if !self.props.secure && self.raw[range.0..range.1] != *text {
            let prev = self.raw[..range.0].chars().next_back();
            if self.history.starts_step(change, prev) {
                let before = self.snapshot();
                self.history.push(before);
            }
        }
        self.raw.replace_range(range.0..range.1, &text);
        self.caret = range.0 + text.len();
        self.anchor = None;
    }

    /// Move the caret, extending the selection or dropping it. A move ends
    /// the run of typing or deleting, so the next edit is a new undo step.
    fn move_caret(&mut self, to: usize, select: bool) {
        if select {
            self.anchor.get_or_insert(self.caret);
        } else {
            self.anchor = None;
        }
        self.caret = to;
        self.history.break_run();
    }

    /// Where a word move to the left lands. A secure field has no words to
    /// show, so its whole value is one.
    fn word_left(&self) -> usize {
        if self.props.secure {
            0
        } else {
            words::prev_word_start(&self.raw, self.caret)
        }
    }

    /// Where a word move to the right lands (see `word_left`).
    fn word_right(&self) -> usize {
        if self.props.secure {
            self.raw.len()
        } else {
            words::next_word_end(&self.raw, self.caret)
        }
    }

    /// The bytes a double or triple click at `shown` selects.
    fn unit_range(&self, unit: SelectUnit, shown: usize, lines: &InputLines) -> (usize, usize) {
        if self.props.secure {
            return (0, self.raw.len());
        }
        match unit {
            SelectUnit::Word => words::segment_at(&self.raw, self.raw_index(shown)),
            SelectUnit::Line => (
                self.raw_index(lines.line_start(shown)),
                self.raw_index(lines.line_end(shown)),
            ),
        }
    }

    fn prev_grapheme(&self) -> usize {
        self.raw[..self.caret]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn next_grapheme(&self) -> usize {
        self.raw[self.caret..]
            .graphemes(true)
            .next()
            .map_or(self.caret, |g| self.caret + g.len())
    }

    /// Takes a value JavaScript set. As on iOS, the caret keeps its
    /// distance from the end, so a rewritten edit leaves it where the user
    /// was typing.
    fn set_value(&mut self, value: &str) {
        if value == self.raw {
            return;
        }
        // Undo would bring back a value JS no longer has.
        self.history.clear();
        let from_end = self.raw.len() - self.caret;
        self.raw = value.to_string();
        self.caret = clamp_boundary(value, value.len().saturating_sub(from_end));
        self.anchor = None;
    }
}

/// How a TextInput shows its text inside its box.
#[derive(Default)]
pub(crate) struct InputView {
    /// The space above a single line, which sits in the middle.
    pub(crate) top: f32,
    pub(crate) scroll: [f32; 2],
    /// The caret and selection with the line height, while it has the focus.
    pub(crate) caret: Option<(CaretGeometry, f32)>,
}

/// Outcome of a text edit on a focused input.
#[derive(Default)]
pub struct TextEdit {
    /// The new value, for onChange (None: only the caret or selection
    /// moved).
    pub text: Option<String>,
    /// Text to hand to the clipboard (Copy/Cut).
    pub copy: Option<String>,
}

impl FabricState {
    /// Current value of a TextInput node.
    pub fn input_text(&self, tag: i32) -> Option<String> {
        self.input(tag).map(|i| i.raw.clone())
    }

    /// What Enter does in a TextInput.
    pub(crate) fn input_submit(&self, tag: i32) -> Option<SubmitBehavior> {
        self.input(tag).map(|i| i.props.submit)
    }

    fn input(&self, tag: i32) -> Option<&InputState> {
        self.nodes.get(&tag)?.input.as_ref()
    }

    /// Shape what a TextInput shows: its value, or the placeholder while
    /// that is empty.
    pub(crate) fn shape_input(&mut self, tag: i32) {
        let Some(input) = self.input(tag) else {
            return;
        };
        let (content, argb, runs) = if input.shows_placeholder() {
            let argb = match input.props.placeholder_argb {
                0 => PLACEHOLDER_ARGB,
                argb => argb,
            };
            let shown = input.props.placeholder.clone();
            let runs = input.shown_runs(&shown);
            (shown, argb, runs)
        } else {
            let shown = input.shown_value();
            let runs = input.shown_runs(&shown);
            (shown, input.argb, runs)
        };
        let style = input.style(argb);
        self.shape_text(tag, &content, style, &runs);
    }

    /// Apply a key to a focused input: caret moves, selection, insertion
    /// and deletion at the caret, and the clipboard commands. Returns None
    /// when the key does not concern text editing. The caller dispatches
    /// onChange with `text`.
    pub fn edit_input(&mut self, tag: i32, key: &Key) -> Option<TextEdit> {
        self.input(tag)?;
        // Line moves need the laid-out text; everything else only `raw`.
        let line_target = match key {
            Key::Up
            | Key::Down
            | Key::SelectUp
            | Key::SelectDown
            | Key::Home
            | Key::End
            | Key::SelectHome
            | Key::SelectEnd
            | Key::DeleteToLineStart => Some(self.line_move(tag, key)?),
            _ => None,
        };
        let input = self.nodes.get_mut(&tag)?.input.as_mut()?;
        let selection = input.selection();
        let editable = input.props.editable;
        let before = input.raw.clone();
        let mut copy = None;
        match key {
            Key::Left => {
                let to = selection.map_or_else(|| input.prev_grapheme(), |(start, _)| start);
                input.move_caret(to, false);
            }
            Key::Right => {
                let to = selection.map_or_else(|| input.next_grapheme(), |(_, end)| end);
                input.move_caret(to, false);
            }
            Key::SelectLeft => input.move_caret(input.prev_grapheme(), true),
            Key::SelectRight => input.move_caret(input.next_grapheme(), true),
            Key::WordLeft => input.move_caret(input.word_left(), false),
            Key::WordRight => input.move_caret(input.word_right(), false),
            Key::SelectWordLeft => input.move_caret(input.word_left(), true),
            Key::SelectWordRight => input.move_caret(input.word_right(), true),
            Key::Up | Key::Down | Key::Home | Key::End => {
                input.move_caret(line_target?, false);
            }
            Key::SelectUp | Key::SelectDown | Key::SelectHome | Key::SelectEnd => {
                input.move_caret(line_target?, true);
            }
            Key::TextStart => input.move_caret(0, false),
            Key::TextEnd => input.move_caret(input.raw.len(), false),
            Key::SelectTextStart => input.move_caret(0, true),
            Key::SelectTextEnd => input.move_caret(input.raw.len(), true),
            Key::SelectAll => {
                input.move_caret(0, false);
                input.anchor = Some(0);
                input.caret = input.raw.len();
            }
            Key::Copy | Key::Cut => {
                // A password stays in its field.
                if let Some((start, end)) = selection.filter(|_| !input.props.secure) {
                    copy = Some(input.raw[start..end].to_string());
                    if *key == Key::Cut && editable {
                        input.replace((start, end), "", Change::Other);
                    }
                }
            }
            Key::Char(c) if editable => {
                let range = input.insertion();
                input.replace(range, c.encode_utf8(&mut [0; 4]), Change::Type(*c));
            }
            Key::Backspace if editable => {
                let range = selection.unwrap_or_else(|| (input.prev_grapheme(), input.caret));
                input.replace(range, "", Change::Delete);
            }
            Key::Delete if editable => {
                let range = selection.unwrap_or_else(|| (input.caret, input.next_grapheme()));
                input.replace(range, "", Change::Delete);
            }
            Key::DeleteWordBack if editable => {
                let range = selection.unwrap_or_else(|| (input.word_left(), input.caret));
                input.replace(range, "", Change::Delete);
            }
            Key::DeleteWordForward if editable => {
                let range = selection.unwrap_or_else(|| (input.caret, input.word_right()));
                input.replace(range, "", Change::Delete);
            }
            Key::DeleteToLineStart if editable => {
                let range = selection.unwrap_or((line_target?, input.caret));
                input.replace(range, "", Change::Delete);
            }
            Key::Undo | Key::Redo if editable && !input.props.secure => {
                let now = input.snapshot();
                let step = match key {
                    Key::Redo => input.history.redo(now),
                    _ => input.history.undo(now),
                };
                if let Some(step) = step {
                    input.restore(step);
                }
            }
            Key::Char(_)
            | Key::Backspace
            | Key::Delete
            | Key::DeleteWordBack
            | Key::DeleteWordForward
            | Key::DeleteToLineStart
            | Key::Undo
            | Key::Redo => {}
            _ => return None,
        }
        Some(TextEdit {
            text: self.input_edited(tag, &before),
            copy,
        })
    }

    /// The focused input, when an input method may compose text for it, and
    /// where on the surface its caret is.
    pub(crate) fn composition_target(&self) -> Option<(i32, [f32; 4])> {
        let tag = self.focused()?;
        self.input(tag)
            .filter(|input| input.props.editable && !input.props.secure)?;
        Some((tag, self.flat.as_ref()?.caret?))
    }

    /// Shows what an input method is composing at the caret; an empty text
    /// ends it. `cursor` is the part it points out.
    pub(crate) fn compose(&mut self, tag: i32, text: &str, cursor: Option<(usize, usize)>) {
        let Some(input) = self.nodes.get_mut(&tag).and_then(|n| n.input.as_mut()) else {
            return;
        };
        let accepts = input.props.editable && !input.props.secure;
        if !accepts || (text.is_empty() && input.composing.is_none()) {
            return;
        }
        let (from, to) = cursor.unwrap_or((text.len(), text.len()));
        input.composing = (!text.is_empty()).then(|| Composing {
            text: text.to_string(),
            cursor: (clamp_boundary(text, from), clamp_boundary(text, to)),
        });
        self.input_changed(tag);
    }

    /// Takes what is being composed into the value as it stands, as when
    /// the field loses the focus. Returns the new value when it changed.
    pub(crate) fn finish_composing(&mut self, tag: i32) -> Option<String> {
        let input = self.nodes.get_mut(&tag)?.input.as_mut()?;
        let text = input.composing.take()?.text;
        self.insert_input_text(tag, &text)
    }

    pub(crate) fn is_composing(&self, tag: i32) -> bool {
        self.input(tag)
            .is_some_and(|input| input.composing.is_some())
    }

    /// Insert text at the caret (a paste, Enter in a multiline field, or
    /// what an input method commits), replacing any selection. Returns the new value when it changed.
    pub fn insert_input_text(&mut self, tag: i32, text: &str) -> Option<String> {
        let input = self.nodes.get_mut(&tag)?.input.as_mut()?;
        if !input.props.editable {
            return None;
        }
        let before = input.raw.clone();
        input.composing = None;
        let range = input.insertion();
        input.replace(range, text, Change::Other);
        self.input_edited(tag, &before)
    }

    /// RN's `setTextAndSelection` command: JS puts back the value it wants
    /// (a refused or rewritten edit) and may place the selection, given in
    /// UTF-16 units. Ignored when an edit has happened since JS decided.
    pub(crate) fn set_input_text(
        &mut self,
        tag: i32,
        event_count: i32,
        text: Option<&str>,
        selection: Option<(usize, usize)>,
    ) {
        let Some(input) = self.nodes.get_mut(&tag).and_then(|n| n.input.as_mut()) else {
            return;
        };
        if event_count < input.edits {
            return;
        }
        if let Some(text) = text {
            input.set_value(text);
        }
        if let Some((start, end)) = selection {
            let start = utf16_to_byte(&input.raw, start);
            input.caret = utf16_to_byte(&input.raw, end);
            input.anchor = (start != input.caret).then_some(start);
            input.history.break_run();
        }
        self.input_changed(tag);
    }

    /// The word or line of a TextInput under a point, as bytes of its value.
    pub(super) fn input_unit_at(
        &mut self,
        tag: i32,
        at: [f32; 2],
        unit: SelectUnit,
    ) -> Option<(usize, usize)> {
        let [x, y] = self.point_in_text(tag, at)?;
        let lines = self.input_lines(tag)?;
        let shown = lines.index_at(x, y);
        Some(self.input(tag)?.unit_range(unit, shown, &lines))
    }

    /// Select a TextInput's value from `anchor` to `caret`.
    pub(super) fn select_in_input(&mut self, tag: i32, anchor: usize, caret: usize) {
        let Some(input) = self.nodes.get_mut(&tag).and_then(|n| n.input.as_mut()) else {
            return;
        };
        // JavaScript may have set a shorter value since the drag began.
        let anchor = clamp_boundary(&input.raw, anchor);
        let caret = clamp_boundary(&input.raw, caret);
        if (input.anchor, input.caret) == (Some(anchor), caret) {
            return;
        }
        input.move_caret(caret, false);
        input.anchor = Some(anchor);
        self.input_changed(tag);
    }

    /// Scroll a multiline TextInput's text by a wheel delta (logical px,
    /// positive toward its end). False when the text cannot move that way,
    /// so the wheel goes on to the ScrollView around the field.
    pub(crate) fn scroll_input_by(&mut self, tag: i32, dy: f32) -> bool {
        if !self.input(tag).is_some_and(|input| input.props.multiline) {
            return false;
        }
        let Some(lines) = self.input_lines(tag) else {
            return false;
        };
        let Some(node) = self.nodes.get_mut(&tag) else {
            return false;
        };
        let view = node.frame[3] - node.content_insets[1] - node.content_insets[3];
        let Some(input) = node.input.as_mut() else {
            return false;
        };
        let offset = lines.scroll_y(input.scroll[1], dy, view);
        if offset == input.scroll[1] {
            return false;
        }
        input.scroll[1] = offset;
        self.input_changed(tag);
        true
    }

    /// Put the caret of a TextInput under a point (logical px). `select`
    /// extends the selection there, as dragging and a Shift-click do.
    pub(crate) fn place_caret(&mut self, tag: i32, at: [f32; 2], select: bool) {
        let Some([x, y]) = self.point_in_text(tag, at) else {
            return;
        };
        let Some(lines) = self.input_lines(tag) else {
            return;
        };
        let shown = lines.index_at(x, y);
        if let Some(input) = self.nodes.get_mut(&tag).and_then(|n| n.input.as_mut()) {
            let to = input.raw_index(shown);
            if select && to == input.caret {
                return;
            }
            input.move_caret(to, select);
        }
        self.input_changed(tag);
    }

    /// Caret and selection geometry of a TextInput, relative to its text
    /// origin, with the line height.
    #[cfg(test)]
    pub(crate) fn input_caret(&mut self, tag: i32) -> Option<(CaretGeometry, f32)> {
        let lines = self.input_lines(tag)?;
        let input = self.input(tag)?;
        let (caret, marked) = input.shown_caret();
        let geometry = caret_geometry(&lines, caret, marked);
        Some((geometry, lines.line_height))
    }

    /// Where a TextInput's text goes in a content box of `size`. A focused
    /// field's text follows its caret when the caret or the box moves; without
    /// the focus, a single line shows its start and a multiline field keeps
    /// the place the wheel left it.
    pub(crate) fn view_input(&mut self, tag: i32, size: [f32; 2]) -> InputView {
        let focused = self.focused() == Some(tag);
        let Some(node) = self.nodes.get_mut(&tag) else {
            return InputView::default();
        };
        let (Some(input), Some(block)) = (node.input.as_mut(), &node.text) else {
            return InputView::default();
        };
        let one_line = !input.props.multiline;
        let spare = size[1] - block.buffer.metrics().line_height;
        let top = if one_line {
            (spare / 2.0).max(0.0).round()
        } else {
            0.0
        };
        if !focused {
            input.followed = None;
            if one_line {
                input.scroll = [0.0; 2];
            }
        }
        let offset = input.scroll;
        if !focused && offset == [0.0; 2] {
            return InputView {
                top,
                ..InputView::default()
            };
        }
        let Some(lines) = self.input_lines(tag) else {
            return InputView::default();
        };
        let Some(input) = self.nodes.get_mut(&tag).and_then(|n| n.input.as_mut()) else {
            return InputView::default();
        };
        let (caret, marked) = input.shown_caret();
        let geometry = caret_geometry(&lines, caret, marked);
        let moved = focused && input.followed != Some((geometry.caret, size));
        if focused {
            input.followed = Some((geometry.caret, size));
        }
        input.scroll = lines.follow(
            offset,
            [size[0], size[1] - top],
            moved.then_some(geometry.caret),
        );
        InputView {
            top,
            scroll: input.scroll,
            caret: focused.then_some((geometry, lines.line_height)),
        }
    }

    /// The laid-out lines of a TextInput's value at its current width.
    fn input_lines(&mut self, tag: i32) -> Option<InputLines> {
        let node = self.nodes.get(&tag)?;
        let input = node.input.as_ref()?;
        let shown = input.shown_value();
        let runs = input.shown_runs(&shown);
        let style = input.style(input.argb);
        let width = (node.frame[2] - node.content_insets[0] - node.content_insets[2]).max(1.0);
        let fonts = self.font_system.clone()?;
        let mut fonts = fonts.borrow_mut();
        let mut block = self.cache.make_block(&mut fonts, &shown, style, &runs);
        let lines = InputLines::lay_out(&mut block, &mut fonts, width);
        self.cache.put_block(block);
        Some(lines)
    }

    /// Where a line key takes the caret, as a byte index into `raw`.
    fn line_move(&mut self, tag: i32, key: &Key) -> Option<usize> {
        let lines = self.input_lines(tag)?;
        let input = self.input(tag)?;
        let caret = input.shown_index(input.caret);
        Some(input.raw_index(match key {
            Key::Up | Key::SelectUp => lines.above(caret),
            Key::Down | Key::SelectDown => lines.below(caret),
            Key::Home | Key::SelectHome | Key::DeleteToLineStart => lines.line_start(caret),
            _ => lines.line_end(caret),
        }))
    }

    /// After an edit: repaint, and count it when the value changed.
    /// Returns the new value in that case.
    fn input_edited(&mut self, tag: i32, before: &str) -> Option<String> {
        let input = self.nodes.get_mut(&tag)?.input.as_mut()?;
        let text = (input.raw != before).then(|| input.raw.clone());
        if text.is_some() {
            input.edits += 1;
        }
        self.input_changed(tag);
        text
    }

    fn input_changed(&mut self, tag: i32) {
        self.shape_input(tag);
        self.dirty = true;
        self.layout_dirty = true;
        self.pending_complex = true;
    }
}

/// The nearest char boundary at or before `i`.
fn clamp_boundary(s: &str, i: usize) -> usize {
    let mut i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Byte index of a UTF-16 offset, as JS counts string positions.
fn utf16_to_byte(s: &str, offset: usize) -> usize {
    let mut units = 0;
    for (i, c) in s.char_indices() {
        if units >= offset {
            return i;
        }
        units += c.len_utf16();
    }
    s.len()
}
