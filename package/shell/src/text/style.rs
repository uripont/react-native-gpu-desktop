//! What a paragraph's own style is made of.

use cosmic_text::{Align, Ellipsize, EllipsizeHeightLimit};

use crate::paint::color::Color;

/// RN `textAlign`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextAlign {
    /// By the script's direction.
    #[default]
    Natural,
    Left,
    Center,
    Right,
    Justify,
}

/// RN `ellipsizeMode`: where text past the line limit is cut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EllipsisAt {
    /// Cut without an ellipsis (`clip`).
    #[default]
    Nowhere,
    Head,
    Middle,
    Tail,
}

/// How a paragraph is laid out as a whole.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Paragraph {
    pub align: TextAlign,
    /// `numberOfLines`; 0 for no limit.
    pub max_lines: usize,
    pub ellipsis: EllipsisAt,
    /// Runs on past the width instead of wrapping (a TextInput of one line).
    pub one_line: bool,
}

impl Paragraph {
    pub(super) fn cosmic_align(self) -> Option<Align> {
        match self.align {
            TextAlign::Natural => None,
            TextAlign::Left => Some(Align::Left),
            TextAlign::Center => Some(Align::Center),
            TextAlign::Right => Some(Align::Right),
            TextAlign::Justify => Some(Align::Justified),
        }
    }

    pub(super) fn cosmic_ellipsize(self) -> Ellipsize {
        let limit = EllipsizeHeightLimit::Lines(self.max_lines);
        match self.ellipsis {
            _ if self.max_lines == 0 => Ellipsize::None,
            EllipsisAt::Nowhere => Ellipsize::None,
            EllipsisAt::Head => Ellipsize::Start(limit),
            EllipsisAt::Middle => Ellipsize::Middle(limit),
            EllipsisAt::Tail => Ellipsize::End(limit),
        }
    }
}

/// The paragraph-level attributes a block is shaped with.
#[derive(Clone, Copy)]
pub struct TextStyle {
    pub font_size: f32,
    pub weight: u16,
    pub line_height: Option<f32>,
    /// Applied at paint time; never part of the shaping key.
    pub color: Color,
    pub paragraph: Paragraph,
    /// Shrinks the text to its box; see `TextCache::fit`.
    pub fit: Option<Fit>,
}

/// How far RN's `adjustsFontSizeToFit` may go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// Of the text's own size, up to 1.
    pub min_scale: f32,
    /// No font gets smaller than this, unless it was.
    pub min_size: f32,
}
