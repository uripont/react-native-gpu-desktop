//! Turns a paragraph's runs into the spans cosmic-text shapes: which font
//! each asks for, and how tall it makes a line.

use std::ops::Range;

use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, UnderlineStyle, Weight,
};

use super::block::ATTACHMENT;
use super::runs::{variant_features, TextRun};
use super::system_fonts::Resolved;
use crate::platform::EMOJI_FAMILY;

/// The spans of a paragraph of rich text: one cosmic-text span per run, with
/// the block's own attributes filling any byte range no run covers.
///
/// Runs are trusted to be ordered and in range (the Fabric host builds
/// them from the AttributedString fragments it also concatenated), but
/// an out-of-order or non-boundary run is skipped rather than panicking
/// on a slice.
pub(super) fn rich_spans<'a>(
    content: &'a str,
    runs: &[TextRun],
    fonts: &[RunFont],
    emoji: &[Range<usize>],
    base: &Attrs<'static>,
) -> Vec<(&'a str, Attrs<'static>)> {
    let mut spans = Vec::with_capacity(runs.len() * 2);
    // A span, cut where it switches to the emoji font and back.
    let mut push = |range: Range<usize>, attrs: Attrs<'static>| {
        let mut at = range.start;
        for part in emoji
            .iter()
            .filter(|p| p.start < range.end && p.end > range.start)
        {
            let (start, end) = (part.start.max(at), part.end.min(range.end));
            spans.push((&content[at..start], attrs.clone()));
            let family = Family::Name(EMOJI_FAMILY);
            spans.push((&content[start..end], attrs.clone().family(family)));
            at = end;
        }
        spans.push((&content[at..range.end], attrs));
    };
    let mut cursor = 0usize;
    for (index, (run, font)) in runs.iter().zip(fonts).enumerate() {
        let end = run.at.saturating_add(run.len);
        if run.at < cursor
            || end > content.len()
            || !content.is_char_boundary(run.at)
            || !content.is_char_boundary(end)
        {
            continue;
        }
        if run.at > cursor {
            push(cursor..run.at, base.clone());
        }
        let attrs = run_attrs(run, *font, base);
        // Leads painting from a glyph back to its run; 0 is no run.
        push(run.at..end, attrs.metadata(index + 1));
        cursor = end;
    }
    if cursor < content.len() {
        push(cursor..content.len(), base.clone());
    }
    spans
}

/// A run's font, and how tall it makes a line.
#[derive(Clone, Copy)]
pub(super) struct RunFont {
    pub face: Face,
    pub line_height: f32,
}

/// A font as the shaper is asked for it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Face {
    /// None for the app's default font.
    pub family: Option<&'static str>,
    pub weight: u16,
    pub style: Style,
}

impl Face {
    pub fn of(run: &TextRun, resolved: Resolved) -> Self {
        let (weight, style) = resolved.face.unwrap_or((run.weight, Style::Normal));
        Face {
            family: resolved.family,
            weight,
            style: if run.italic { Style::Italic } else { style },
        }
    }

    pub fn family(self) -> Family<'static> {
        self.family.map_or(Family::SansSerif, Family::Name)
    }
}

pub(super) fn run_attrs(run: &TextRun, font: RunFont, base: &Attrs<'static>) -> Attrs<'static> {
    // cosmic-text makes a line as tall as the tallest of the runs that have
    // metrics, so every run needs them.
    let mut attrs = base
        .clone()
        .family(font.face.family())
        .weight(Weight(font.face.weight))
        .style(font.face.style)
        .metrics(Metrics::new(run.size, font.line_height));
    if run.variant != 0 {
        attrs = attrs.font_features(variant_features(run.variant));
    }
    // RN's letterSpacing is logical px; cosmic-text's tracking is EM.
    if run.letter_spacing != 0.0 && run.size > 0.0 {
        attrs = attrs.letter_spacing(run.letter_spacing / run.size);
    }
    if run.deco & 1 != 0 {
        attrs = attrs.underline(UnderlineStyle::Single);
    }
    if run.deco & 2 != 0 {
        attrs = attrs.strikethrough();
    }
    attrs
}

/// The width a font gives the character that stands for a view.
pub(super) fn attachment_advance(fonts: &mut FontSystem, attrs: &Attrs<'static>, size: f32) -> f32 {
    let mut buffer = Buffer::new(fonts, Metrics::new(size, size));
    buffer.set_text(ATTACHMENT, attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(fonts, false);
    let width = buffer.layout_runs().map(|line| line.line_w).sum();
    width
}
