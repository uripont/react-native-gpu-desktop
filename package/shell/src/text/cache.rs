//! Shaped-text cache: cosmic-text buffers keyed by
//! content + shaping-relevant style, recycled across commits (most text
//! is unchanged, and shaping is by far the biggest per-change cost),
//! with a per-width measurement memo so recycled paragraphs answer
//! Fabric's measure calls without re-shaping.

use std::borrow::Cow;
use std::collections::HashMap;

use cosmic_text::fontdb::Query;
use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, Weight, Wrap};

use super::block::{measure_block, TextBlock};
use super::runs::{FontFamily, TextRun};
use super::shape::{attachment_advance, rich_spans, run_attrs, Face, RunFont};
use super::style::{Paragraph, TextStyle};
use super::system_fonts::SystemFonts;

/// The hashable projection of what a run changes in the shaped buffer.
/// Its colors are not in it: they are looked up when painting.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct RunKey {
    at: u32,
    len: u32,
    size: u32,
    weight: u16,
    italic: bool,
    spacing: u32,
    deco: u8,
    family: FontFamily,
    variant: u32,
    attachment: Option<[u32; 2]>,
}

/// Cache key for shaped text: content + the styles that affect shaping.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct TextKey {
    pub(super) text: String,
    font_size: u32,
    weight: u16,
    /// The app's own, which a view in the text does not change.
    pub(super) line_height: Option<u32>,
    runs: Vec<RunKey>,
    pub(super) paragraph: Paragraph,
}

pub(super) fn text_key(content: &str, style: &TextStyle, runs: &[TextRun]) -> TextKey {
    TextKey {
        paragraph: style.paragraph,
        text: content.to_string(),
        font_size: style.font_size.to_bits(),
        weight: style.weight,
        line_height: style.line_height.map(f32::to_bits),
        runs: runs
            .iter()
            .map(|r| RunKey {
                at: r.at as u32,
                len: r.len as u32,
                size: r.size.to_bits(),
                weight: r.weight,
                italic: r.italic,
                spacing: r.letter_spacing.to_bits(),
                deco: r.deco,
                family: r.family,
                variant: r.variant,
                attachment: r.attachment.map(|size| size.map(f32::to_bits)),
            })
            .collect(),
    }
}

/// A shaped buffer plus its measurement memo (constraint -> size), so a
/// recycled paragraph answers Fabric's measure calls without re-shaping.
pub struct CachedText {
    pub(super) buffer: Buffer,
    pub(super) memo: Vec<(u32, [f32; 2])>,
}

/// Recycles shaped cosmic-text buffers across commits.
#[derive(Default)]
pub struct TextCache {
    map: HashMap<TextKey, Vec<CachedText>>,
    pub(super) len: usize,
    system_fonts: SystemFonts,
    /// How tall each font makes a line, for a font size of 1.
    line_heights: HashMap<Face, f32>,
}

impl TextCache {
    fn take(&mut self, key: &TextKey) -> Option<CachedText> {
        let entries = self.map.get_mut(key)?;
        let buf = entries.pop()?;
        if entries.is_empty() {
            self.map.remove(key);
        }
        self.len -= 1;
        Some(buf)
    }

    pub(super) fn put(&mut self, key: TextKey, entry: CachedText) {
        // Bounded: at the limit the cache starts over, and text still in
        // use is shaped again on demand.
        if self.len >= 1024 {
            self.map.clear();
            self.len = 0;
        }
        self.map.entry(key).or_default().push(entry);
        self.len += 1;
    }

    /// How tall a line is: the app's `lineHeight`, or the ascent and descent
    /// of `face`, as on iOS.
    fn line_height(
        &mut self,
        fonts: &mut FontSystem,
        style: &TextStyle,
        face: Face,
        size: f32,
    ) -> f32 {
        if let Some(line_height) = style.line_height {
            return line_height;
        }
        let of_one = self.line_heights.entry(face).or_insert_with(|| {
            let font = fonts.db().query(&Query {
                families: &[face.family(), Family::SansSerif],
                weight: Weight(face.weight),
                style: face.style,
                ..Query::default()
            });
            font.and_then(|id| fonts.get_font(id, Weight(face.weight)))
                .map(|font| {
                    let metrics = font.metrics();
                    (metrics.ascent - metrics.descent) / f32::from(metrics.units_per_em)
                })
                .filter(|height| *height > 0.0)
                .unwrap_or(1.2)
        });
        *of_one * size
    }

    pub(super) fn make(
        &mut self,
        content: &str,
        style: &TextStyle,
        runs: &[TextRun],
        font_system: &mut FontSystem,
    ) -> (TextKey, CachedText) {
        let key = text_key(content, style, runs);
        let entry = self.take(&key).unwrap_or_else(|| {
            let own_face = Face {
                family: None,
                weight: style.weight,
                style: Style::Normal,
            };
            let own_line_height = self.line_height(font_system, style, own_face, style.font_size);
            let run_fonts: Vec<RunFont> = runs
                .iter()
                .map(|run| {
                    let resolved = self.system_fonts.resolve(font_system, run.family);
                    let face = Face::of(run, resolved);
                    RunFont {
                        face,
                        line_height: self.line_height(font_system, style, face, run.size),
                    }
                })
                .collect();
            self.system_fonts.cover(font_system, content);
            let emoji = self.system_fonts.emoji_parts(font_system, content);
            let mut buffer =
                Buffer::new(font_system, Metrics::new(style.font_size, own_line_height));
            buffer.set_ellipsize(style.paragraph.cosmic_ellipsize());
            if style.paragraph.one_line {
                buffer.set_wrap(Wrap::None);
            }
            let align = style.paragraph.cosmic_align();
            let base = Attrs::new()
                .family(Family::SansSerif)
                .weight(Weight(style.weight));
            if runs.is_empty() && emoji.is_empty() {
                buffer.set_text(content, &base, Shaping::Advanced, align);
            } else {
                // A view's character is made as wide as the view.
                let mut runs = runs.to_vec();
                for (run, font) in runs.iter_mut().zip(&run_fonts) {
                    if let Some([width, _]) = run.attachment {
                        run.letter_spacing = 0.0;
                        let attrs = run_attrs(run, *font, &base);
                        let own = attachment_advance(font_system, &attrs, run.size);
                        run.letter_spacing = width - own;
                    }
                }
                let spans = rich_spans(content, &runs, &run_fonts, &emoji, &base);
                buffer.set_rich_text(spans, &base, Shaping::Advanced, align);
            }
            CachedText {
                buffer,
                memo: Vec::new(),
            }
        });
        (key, entry)
    }

    /// Build a shaped text block from Fabric's TextAttributes. `runs`
    /// carries the nested spans; empty means the paragraph is uniform.
    pub fn make_block(
        &mut self,
        font_system: &mut FontSystem,
        content: &str,
        style: TextStyle,
        runs: &[TextRun],
    ) -> TextBlock {
        let (key, entry) = self.make(content, &style, runs, font_system);
        TextBlock {
            buffer: entry.buffer,
            color: style.color,
            runs: runs.to_vec(),
            key,
            measure_memo: entry.memo,
        }
    }

    /// The style and runs that make a text with a `fit` fit in `room` (width
    /// and height, which may be infinite) and in its line limit: its own, or
    /// smaller ones. The sizes tried are the same whatever the room, so a box
    /// as big as the shrunk text gives the same answer again.
    pub fn fit<'a>(
        &mut self,
        fonts: &mut FontSystem,
        content: &str,
        style: TextStyle,
        runs: &'a [TextRun],
        room: [f32; 2],
    ) -> (TextStyle, Cow<'a, [TextRun]>) {
        const STEPS: u32 = 128;
        let Some(fit) = style.fit else {
            return (style, Cow::Borrowed(runs));
        };
        let sizes = runs.iter().map(|run| run.size);
        let biggest = sizes.fold(style.font_size, f32::max).max(1.0);
        let smallest_scale = fit.min_scale.max(fit.min_size / biggest).min(1.0);
        let scaled = |step: u32| {
            let scale = 1.0 - (1.0 - smallest_scale) * step as f32 / STEPS as f32;
            let resize = |size: f32| (size * scale).max(size.min(fit.min_size));
            let style = TextStyle {
                font_size: resize(style.font_size),
                ..style
            };
            let mut runs = runs.to_vec();
            for run in &mut runs {
                run.size = resize(run.size);
            }
            (style, runs)
        };
        let max_lines = match style.paragraph.max_lines {
            0 => usize::MAX,
            lines => lines,
        };
        let mut fits = |step: u32| {
            let (mut style, runs) = scaled(step);
            // Every line it takes, not only those that show.
            style.paragraph.max_lines = 0;
            let mut block = self.make_block(fonts, content, style, &runs);
            let (width, height) = measure_block(&mut block, fonts, room[0]);
            // The size may be remembered, and the lines laid out for another.
            let room_width = room[0].is_finite().then_some(room[0]);
            block.buffer.set_size(room_width, None);
            block.buffer.shape_until_scroll(fonts, false);
            let lines = block.buffer.layout_runs().count();
            self.put_block(block);
            // Measured sizes are whole pixels.
            lines <= max_lines && width < room[0] + 1.0 && height < room[1] + 1.0
        };
        // The first step that fits, else the last.
        let (mut low, mut high) = (0, STEPS);
        while low < high {
            let middle = (low + high) / 2;
            if fits(middle) {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        if low == 0 {
            return (style, Cow::Borrowed(runs));
        }
        let (style, runs) = scaled(low);
        (style, Cow::Owned(runs))
    }

    /// Adds a font of the app's to the loaded ones, as the family `name`.
    /// Text drawn from now on finds it.
    pub fn add_font(
        &mut self,
        font_system: &mut FontSystem,
        name: &str,
        file: Vec<u8>,
    ) -> Result<(), String> {
        self.system_fonts.add_named(font_system, name, file)?;
        // Shaped without it.
        self.map.clear();
        self.line_heights.clear();
        self.len = 0;
        Ok(())
    }

    /// Recycle a single block (node removal or update).
    pub fn put_block(&mut self, block: TextBlock) {
        self.put(
            block.key,
            CachedText {
                buffer: block.buffer,
                memo: block.measure_memo,
            },
        );
    }
}
