//! Selecting text with the mouse: in a `<Text selectable>`, whose selection
//! is kept here, and in a TextInput, which keeps its own (`text_edit`). One
//! text on the surface has a selection at a time.

use crate::fabric::FabricState;
use crate::scene::{affine_apply, affine_invert};
use crate::text::ATTACHMENT;

use super::caret::{caret_geometry, InputLines};
use super::{words, SelectUnit};

/// What is selected of a selectable text, in bytes of what it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TextSelection {
    tag: i32,
    anchor: usize,
    caret: usize,
}

impl TextSelection {
    pub(crate) fn tag(&self) -> i32 {
        self.tag
    }

    /// Its start and end; none when it is only a place.
    fn range(&self) -> Option<(usize, usize)> {
        let (start, end) = (self.anchor.min(self.caret), self.anchor.max(self.caret));
        (start < end).then_some((start, end))
    }
}

/// The main button held since a press on a text, which its moves select in:
/// by character, or by word or line after a double or triple click.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TextDrag {
    pub(super) tag: i32,
    /// The word or line clicked on, in bytes; it stays selected.
    unit: Option<(SelectUnit, (usize, usize))>,
}

impl FabricState {
    /// The main button went down on the node `tag`, if any, for the
    /// `clicks`th time in a row; `extend` keeps the selection's other end.
    /// Returns the drag that may follow, for `drag_text`.
    pub(crate) fn press_text(
        &mut self,
        tag: Option<i32>,
        at: [f32; 2],
        clicks: u8,
        extend: bool,
    ) -> Option<TextDrag> {
        let tag = tag.filter(|tag| self.is_field(*tag) || self.is_selectable(*tag));
        if tag != self.selected_tag() {
            self.set_text_selection(None);
        }
        let tag = tag?;
        let unit = match clicks {
            2 => Some(SelectUnit::Word),
            3 => Some(SelectUnit::Line),
            _ => None,
        };
        let unit = unit
            .filter(|_| !extend)
            .and_then(|unit| Some((unit, self.unit_at(tag, at, unit)?)));
        match unit {
            Some((_, (start, end))) => self.select_range(tag, start, end),
            None => self.select_to(tag, at, extend),
        }
        Some(TextDrag { tag, unit })
    }

    /// The pointer moved during `drag`. What a double or triple click
    /// selected only grows, so a move within it changes nothing: macOS
    /// reports one with every release.
    pub(crate) fn drag_text(&mut self, drag: TextDrag, at: [f32; 2]) {
        let TextDrag { tag, unit } = drag;
        let Some((unit, (start, end))) = unit else {
            return self.select_to(tag, at, true);
        };
        // The text has changed since, and lost its selection.
        if !self.is_field(tag) && self.selected_tag() != Some(tag) {
            return;
        }
        let Some((to_start, to_end)) = self.unit_at(tag, at, unit) else {
            return;
        };
        if to_start < start {
            self.select_range(tag, end, to_start);
        } else {
            self.select_range(tag, start, to_end.max(end));
        }
    }

    /// Whether a Shift-click on `tag` extends a selection it has.
    pub(crate) fn has_selection_in(&self, tag: i32) -> bool {
        self.selected_tag() == Some(tag) || (self.is_field(tag) && self.focused() == Some(tag))
    }

    /// Put the caret under a point, or with `extend` take the selection there.
    fn select_to(&mut self, tag: i32, at: [f32; 2], extend: bool) {
        if self.is_field(tag) {
            return self.place_caret(tag, at, extend);
        }
        let Some(caret) = self.text_index_at(tag, at) else {
            return;
        };
        let anchor = self
            .text_selection
            .filter(|selection| extend && selection.tag == tag)
            .map_or(caret, |selection| selection.anchor);
        self.set_text_selection(Some(TextSelection { tag, anchor, caret }));
    }

    /// The word or line under a point, in bytes; a line of a text is its
    /// whole paragraph.
    fn unit_at(&mut self, tag: i32, at: [f32; 2], unit: SelectUnit) -> Option<(usize, usize)> {
        if self.is_field(tag) {
            return self.input_unit_at(tag, at, unit);
        }
        let index = self.text_index_at(tag, at)?;
        let text = self.text_content(tag)?;
        Some(match unit {
            SelectUnit::Word => words::segment_at(text, index),
            SelectUnit::Line => (
                text[..index].rfind('\n').map_or(0, |i| i + 1),
                text[index..].find('\n').map_or(text.len(), |i| index + i),
            ),
        })
    }

    fn select_range(&mut self, tag: i32, anchor: usize, caret: usize) {
        if self.is_field(tag) {
            return self.select_in_input(tag, anchor, caret);
        }
        self.set_text_selection(Some(TextSelection { tag, anchor, caret }));
    }

    /// Selects all of the text last clicked. False when that is no
    /// selectable text.
    pub(crate) fn select_all_text(&mut self) -> bool {
        let Some(tag) = self.selected_tag() else {
            return false;
        };
        let Some(caret) = self.text_content(tag).map(str::len) else {
            return false;
        };
        self.set_text_selection(Some(TextSelection {
            tag,
            anchor: 0,
            caret,
        }));
        true
    }

    /// What is selected, without what stands for the views in it.
    pub(crate) fn selected_text(&self) -> Option<String> {
        let selection = self.text_selection?;
        let (start, end) = selection.range()?;
        let text = self.text_content(selection.tag)?.get(start..end)?;
        Some(text.replace(ATTACHMENT, ""))
    }

    /// Drops the selection of `tag` when it is about to show another text, or
    /// can no longer be selected.
    pub(crate) fn check_text_selection(&mut self, tag: i32, content: &str, selectable: bool) {
        if self.selected_tag() == Some(tag)
            && !(selectable && self.text_content(tag) == Some(content))
        {
            self.set_text_selection(None);
        }
    }

    pub(crate) fn clear_text_selection(&mut self) {
        self.set_text_selection(None);
    }

    /// The boxes to paint behind the selected text of `tag`, relative to the
    /// text's origin.
    pub(crate) fn selection_rects(&mut self, tag: i32) -> Vec<[f32; 4]> {
        let range = self
            .text_selection
            .filter(|selection| selection.tag == tag)
            .and_then(|selection| selection.range());
        // Most texts have none, and laying out their lines is not free.
        let Some(range) = range else {
            return Vec::new();
        };
        self.text_lines(tag)
            .map(|lines| caret_geometry(&lines, range.1, Some(range)).selection)
            .unwrap_or_default()
    }

    /// A point on the surface, relative to where the text of `tag` starts in
    /// the last flattened frame.
    pub(super) fn point_in_text(&self, tag: i32, at: [f32; 2]) -> Option<[f32; 2]> {
        let flat = self.flat.as_ref()?;
        let index = flat.text_tags.iter().position(|&t| t == tag)?;
        let text = flat.paint.texts.iter().find(|t| t.text_idx == index)?;
        let [x, y] = affine_apply(affine_invert(*flat.node_xf.get(&tag)?)?, at);
        let origin = text.origin();
        Some([x - origin[0], y - origin[1]])
    }

    fn text_index_at(&mut self, tag: i32, at: [f32; 2]) -> Option<usize> {
        let [x, y] = self.point_in_text(tag, at)?;
        Some(self.text_lines(tag)?.index_at(x, y))
    }

    /// The lines of a selectable text as it is painted.
    fn text_lines(&mut self, tag: i32) -> Option<InputLines> {
        let fonts = self.font_system.clone()?;
        let node = self.nodes.get_mut(&tag)?;
        let width = node.frame[2] - node.content_insets[0] - node.content_insets[2];
        let block = node.text.as_mut()?;
        let lines = InputLines::lay_out(block, &mut fonts.borrow_mut(), width);
        Some(lines)
    }

    fn text_content(&self, tag: i32) -> Option<&str> {
        Some(self.nodes.get(&tag)?.text.as_ref()?.content())
    }

    fn is_field(&self, tag: i32) -> bool {
        self.nodes.get(&tag).is_some_and(|n| n.input.is_some())
    }

    fn is_selectable(&self, tag: i32) -> bool {
        self.nodes.get(&tag).is_some_and(|n| n.selectable)
    }

    fn selected_tag(&self) -> Option<i32> {
        self.text_selection.map(|selection| selection.tag)
    }

    fn set_text_selection(&mut self, selection: Option<TextSelection>) {
        if self.text_selection != selection {
            self.text_selection = selection;
            self.dirty = true;
            self.layout_dirty = true;
            self.pending_complex = true;
        }
    }
}
