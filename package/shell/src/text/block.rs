//! A shaped paragraph: its lines, the views and boxes in it, and its size.

use cosmic_text::{
    Buffer, DecorationMetrics, Ellipsize, FontSystem, LayoutGlyph, LayoutRun, UnderlineStyle,
};

use super::cache::{text_key, TextKey};
use super::runs::TextRun;
use super::style::{Paragraph, TextAlign, TextStyle};
use crate::fabric::argb_to_color;
use crate::paint::color::Color;

/// What stands for a view or image in a paragraph's text.
pub const ATTACHMENT: &str = "\u{FFFC}";

/// A box drawn with a line of text (an underline, a strike, a span's
/// background), relative to the text's origin.
pub struct Decoration {
    pub rect: [f32; 4],
    pub color: Color,
}

pub struct TextBlock {
    pub buffer: Buffer,
    /// The paragraph's own color.
    pub color: Color,
    /// The spans, for what is looked up when painting (see `run`).
    pub runs: Vec<TextRun>,
    pub key: TextKey,
    pub(super) measure_memo: Vec<(u32, [f32; 2])>,
}

impl TextBlock {
    /// The paragraph's text, as shaped.
    pub fn content(&self) -> &str {
        &self.key.text
    }

    /// Takes new colors when nothing that affects shaping changed;
    /// otherwise returns false, and the text has to be shaped again.
    pub fn restyle(&mut self, content: &str, style: &TextStyle, runs: &[TextRun]) -> bool {
        if self.key != text_key(content, style, runs) {
            return false;
        }
        self.color = style.color;
        self.runs.clear();
        self.runs.extend_from_slice(runs);
        true
    }

    /// The span a glyph belongs to, when the paragraph has spans.
    pub(crate) fn run(&self, glyph: &LayoutGlyph) -> Option<&TextRun> {
        self.runs.get(glyph.metadata.checked_sub(1)?)
    }

    /// The color of a span's text. The first run's is the paragraph's own,
    /// which the caller may have replaced (a placeholder's color).
    pub(crate) fn run_color(&self, run: Option<&TextRun>) -> Color {
        let own = self.runs.first().map_or(0, |first| first.argb);
        run.filter(|run| run.argb != own)
            .and_then(|run| argb_to_color(run.argb))
            .unwrap_or(self.color)
    }

    pub(crate) fn paragraph(&self) -> Paragraph {
        self.key.paragraph
    }

    /// The laid-out lines that show. cosmic-text limits each source line
    /// on its own, so a text with line breaks can have more. A line is as
    /// tall as the views on it, which stand on its baseline.
    pub(crate) fn visible_lines(&self) -> impl Iterator<Item = LayoutRun<'_>> {
        let limit = match self.key.paragraph.max_lines {
            0 => usize::MAX,
            lines => lines,
        };
        let views =
            self.key.line_height.is_none() && self.runs.iter().any(|r| r.attachment.is_some());
        let mut added = 0.0;
        self.buffer.layout_runs().take(limit).map(move |mut line| {
            line.line_top += added;
            line.line_y += added;
            if views {
                let tallest = line
                    .glyphs
                    .iter()
                    .filter_map(|glyph| self.run(glyph)?.attachment)
                    .fold(0.0, |tallest: f32, [_, height]| tallest.max(height));
                let more = (tallest - (line.line_y - line.line_top)).max(0.0);
                line.line_y += more;
                line.line_height += more;
                added += more;
            }
            line
        })
    }

    /// The top left corner of each view in the text, in order; None for
    /// one in a part that is cut off. The text is laid out.
    fn attachment_places(&self) -> Vec<Option<[f32; 2]>> {
        let views: Vec<usize> = (0..self.runs.len())
            .filter(|i| self.runs[*i].attachment.is_some())
            .collect();
        let mut places = vec![None; views.len()];
        if views.is_empty() {
            return places;
        }
        for line in self.visible_lines() {
            let shift = self.line_shift(&line);
            for glyph in line.glyphs {
                let Some([_, height]) = self.run(glyph).and_then(|run| run.attachment) else {
                    continue;
                };
                if let Ok(i) = views.binary_search(&(glyph.metadata - 1)) {
                    places[i] = Some([glyph.x + shift, line.line_y - height]);
                }
            }
        }
        places
    }

    /// How far to move a line sideways: cosmic-text starts a last line it
    /// may ellipsize with the space the line was wrapped at.
    pub(crate) fn line_shift(&self, line: &LayoutRun<'_>) -> f32 {
        let paragraph = self.key.paragraph;
        let Some(first) = line.glyphs.iter().min_by_key(|glyph| glyph.start) else {
            return 0.0;
        };
        let blank = line
            .text
            .get(first.start..first.end)
            .is_some_and(|text| text.trim().is_empty());
        if paragraph.cosmic_ellipsize() == Ellipsize::None || first.start == 0 || !blank {
            return 0.0;
        }
        match (paragraph.align, line.rtl) {
            (TextAlign::Natural | TextAlign::Justify | TextAlign::Left, false) => -first.w,
            (TextAlign::Natural | TextAlign::Justify | TextAlign::Right, true) => first.w,
            (TextAlign::Center, false) => -first.w / 2.0,
            (TextAlign::Center, true) => first.w / 2.0,
            (TextAlign::Right, false) | (TextAlign::Left, true) => 0.0,
        }
    }

    /// Whether `decorations` or `backgrounds` would return anything.
    pub fn is_decorated(&self) -> bool {
        self.runs
            .iter()
            .any(|run| run.deco != 0 || run.background != 0)
    }

    /// How far a span's shadow reaches beyond the glyphs, at most; none
    /// when no span casts one.
    pub fn shadow_reach(&self) -> Option<f32> {
        self.runs
            .iter()
            .filter_map(|run| run.shadow)
            .map(|s| s.radius * 1.5 + s.offset[0].abs().max(s.offset[1].abs()))
            .reduce(f32::max)
    }

    /// Lays the text out at `width` and returns the boxes behind its
    /// spans, then its underlines and strikes.
    pub fn decorations(&mut self, fonts: &mut FontSystem, width: f32) -> Vec<Decoration> {
        self.buffer.set_size(Some(width), None);
        self.buffer.shape_until_scroll(fonts, false);
        let mut out = Vec::new();
        for line in self.visible_lines() {
            let shift = self.line_shift(&line);
            for glyphs in spans_of(line.glyphs) {
                let background = self.run(&glyphs[0]).map_or(0, |run| run.background);
                if let Some(color) = argb_to_color(background) {
                    let (left, width) = extent(glyphs);
                    out.push(Decoration {
                        rect: [left + shift, line.line_top, width, line.line_height],
                        color,
                    });
                }
            }
        }
        for line in self.visible_lines() {
            let shift = self.line_shift(&line);
            for span in line.decorations {
                for glyphs in spans_of(&line.glyphs[span.glyph_range.clone()]) {
                    let run = self.run(&glyphs[0]);
                    let color = run
                        .and_then(|run| argb_to_color(run.deco_argb))
                        .unwrap_or_else(|| self.run_color(run));
                    let (left, width) = extent(glyphs);
                    let mut push = |metrics: DecorationMetrics| {
                        out.push(Decoration {
                            rect: [
                                left + shift,
                                // On whole pixels, so a thin line is not
                                // smeared over two.
                                (line.line_y - metrics.offset * span.font_size).round(),
                                width,
                                (metrics.thickness * span.font_size).max(1.0).round(),
                            ],
                            color,
                        });
                    };
                    if span.data.text_decoration.underline != UnderlineStyle::None {
                        push(span.data.underline_metrics);
                    }
                    if span.data.text_decoration.strikethrough {
                        push(span.data.strikethrough_metrics);
                    }
                }
            }
        }
        out
    }
}

/// The stretches of a line's glyphs that belong to one span each.
fn spans_of(glyphs: &[LayoutGlyph]) -> impl Iterator<Item = &[LayoutGlyph]> {
    glyphs.chunk_by(|a, b| a.metadata == b.metadata)
}

/// The left edge and width of neighbouring glyphs. Right-to-left glyphs are
/// stored in reverse, so neither end is known to be first.
fn extent(glyphs: &[LayoutGlyph]) -> (f32, f32) {
    let (left, right) = glyphs.iter().fold((f32::MAX, f32::MIN), |(l, r), g| {
        (l.min(g.x), r.max(g.x + g.w))
    });
    (left, (right - left).max(0.0))
}

/// Measure a block at a width constraint (Fabric's TextLayoutManager),
/// memoized per width so recycled buffers answer fresh measure passes
/// without re-shaping. A non-finite `max_width` measures unconstrained.
pub fn measure_block(
    block: &mut TextBlock,
    font_system: &mut FontSystem,
    max_width: f32,
) -> (f32, f32) {
    let width_constraint = max_width.is_finite().then_some(max_width);
    let memo_key = width_constraint.map_or(u32::MAX, f32::to_bits);
    if let Some((_, size)) = block.measure_memo.iter().find(|(k, _)| *k == memo_key) {
        return (size[0], size[1]);
    }
    block.buffer.set_size(width_constraint, None);
    block.buffer.shape_until_scroll(font_system, false);
    // Sum the laid-out runs' own heights rather than multiplying by the
    // buffer's default: a line carrying a bigger nested span is taller
    // than the paragraph's metrics say, and a box measured too short
    // clips it.
    let (mut width, mut height) = (0.0f32, 0.0f32);
    for run in block.visible_lines() {
        width = width.max(run.line_w);
        height += run.line_height;
    }
    let (width, height) = (width.ceil(), height.ceil());
    if block.measure_memo.len() < 16 {
        block.measure_memo.push((memo_key, [width, height]));
    }
    (width, height)
}

/// Where the views of a text go when it is laid out in `width`, in order;
/// None for one that is cut off.
pub fn place_attachments(
    block: &mut TextBlock,
    font_system: &mut FontSystem,
    width: f32,
) -> Vec<Option<[f32; 2]>> {
    if block.runs.iter().all(|run| run.attachment.is_none()) {
        return Vec::new();
    }
    block
        .buffer
        .set_size(width.is_finite().then_some(width), None);
    block.buffer.shape_until_scroll(font_system, false);
    block.attachment_places()
}

/// A line of a text, as RN's `onTextLayout` reports it.
pub struct MeasuredLine {
    pub text: String,
    /// x, y, width and height.
    pub rect: [f32; 4],
    /// From the line's top.
    pub baseline: f32,
    /// Of the line's first font.
    pub cap_height: f32,
    pub x_height: f32,
}

/// The lines of a text laid out in `width`. Their texts together are the
/// whole text, or the part of it that shows.
pub fn measure_lines(
    block: &mut TextBlock,
    font_system: &mut FontSystem,
    width: f32,
) -> Vec<MeasuredLine> {
    block.buffer.set_size(Some(width), None);
    block.buffer.shape_until_scroll(font_system, false);
    let mut out: Vec<MeasuredLine> = Vec::new();
    let start_of = |line: &LayoutRun<'_>| line.glyphs.iter().map(|g| g.start).min();
    let mut lines = block.visible_lines().peekable();
    while let Some(line) = lines.next() {
        let start = start_of(&line).unwrap_or(0);
        let glyphs_end = line.glyphs.iter().map(|g| g.end).max().unwrap_or(0);
        // The space a line wraps at has no glyph, but is part of its text.
        let next = lines.peek();
        let end = match next.filter(|next| next.line_i == line.line_i) {
            Some(next) => start_of(next).unwrap_or(glyphs_end),
            None if line.text[glyphs_end..].trim().is_empty() => line.text.len(),
            None => glyphs_end,
        };
        let mut text = line.text.get(start..end).unwrap_or_default().to_owned();
        if next.is_some_and(|next| next.line_i != line.line_i) {
            text.push('\n');
        }
        let left = line.glyphs.iter().map(|g| g.x).reduce(f32::min);
        let [cap_height, x_height] = line.glyphs.first().map_or([0.0; 2], |glyph| {
            let font = font_system.get_font(glyph.font_id, glyph.font_weight);
            font.map_or([0.0; 2], |font| {
                let metrics = font.as_swash().metrics(&[]).scale(glyph.font_size);
                [metrics.cap_height, metrics.x_height]
            })
        });
        out.push(MeasuredLine {
            text,
            rect: [
                left.unwrap_or(0.0) + block.line_shift(&line),
                line.line_top,
                line.line_w,
                line.line_height,
            ],
            baseline: line.line_y - line.line_top,
            cap_height,
            x_height,
        });
    }
    out
}
