//! Where the caret goes in a laid-out text: its position and the
//! selection's spans for painting, and the text index under a point or on
//! the line above or below.

use cosmic_text::FontSystem;

use crate::text::{TextAlign, TextBlock};

pub(crate) const CARET_WIDTH: f32 = 1.5;

/// One visual line. Indices are byte offsets into the whole shown text.
struct Line {
    top: f32,
    height: f32,
    start: usize,
    end: usize,
    /// Every place the caret can stand on this line, with its x.
    stops: Vec<(usize, f32)>,
}

/// The visual lines of a text at one width.
pub(crate) struct InputLines {
    lines: Vec<Line>,
    pub(crate) line_height: f32,
}

impl InputLines {
    pub(crate) fn lay_out(block: &mut TextBlock, fonts: &mut FontSystem, width: f32) -> Self {
        let align = block.paragraph().align;
        block.buffer.set_size(Some(width), None);
        block.buffer.shape_until_scroll(fonts, false);
        let buffer = &block.buffer;
        // cosmic-text counts bytes per paragraph (a line of the source
        // text), so find where each one starts.
        let mut offsets = Vec::with_capacity(buffer.lines.len());
        let mut at = 0;
        for line in &buffer.lines {
            offsets.push(at);
            at += line.text().len() + line.ending().as_str().len();
        }
        // An empty line has no glyph to stand next to.
        let empty_x = match align {
            TextAlign::Center => width / 2.0,
            TextAlign::Right => width,
            _ => 0.0,
        };
        let lines = block
            .visible_lines()
            .map(|run| {
                let shift = block.line_shift(&run);
                let base = offsets.get(run.line_i).copied().unwrap_or(0);
                let mut stops: Vec<(usize, f32)> = run
                    .glyphs
                    .iter()
                    .flat_map(|g| {
                        let (left, right) = (g.x + shift, g.x + shift + g.w);
                        let (from, to) = if g.level.is_rtl() {
                            (right, left)
                        } else {
                            (left, right)
                        };
                        [(base + g.start, from), (base + g.end, to)]
                    })
                    .collect();
                stops.sort_by_key(|(index, _)| *index);
                stops.dedup_by_key(|(index, _)| *index);
                if stops.is_empty() {
                    stops.push((base, empty_x));
                }
                Line {
                    top: run.line_top,
                    height: run.line_height,
                    start: stops[0].0,
                    end: stops[stops.len() - 1].0,
                    stops,
                }
            })
            .collect();
        InputLines {
            lines,
            line_height: buffer.metrics().line_height,
        }
    }

    /// Bottom of the laid-out text.
    fn bottom(&self) -> f32 {
        self.lines.last().map_or(0.0, |l| l.top + l.height)
    }

    /// The offset that shows the caret in a box of `view` size, moved no
    /// further from `offset` than it takes, and never past the text. With
    /// no caret to show, the offset is only kept within the text.
    pub(crate) fn follow(
        &self,
        offset: [f32; 2],
        view: [f32; 2],
        caret: Option<(f32, f32)>,
    ) -> [f32; 2] {
        let xs = || self.lines.iter().flat_map(|l| &l.stops).map(|(_, x)| *x);
        let left = xs().fold(0.0, f32::min);
        let mut right = xs().fold(0.0, f32::max);
        // The caret needs room at the end of a text that does not fit.
        if right - left > view[0] {
            right += CARET_WIDTH;
        }
        let bottom = self.bottom();
        let shift = |offset: f32, view: f32, span: Option<[f32; 2]>, [start, end]: [f32; 2]| {
            let last = (end - view).max(start);
            let kept = match span {
                Some([from, to]) => offset.max(to - view).min(from),
                None => offset,
            };
            kept.clamp(start, last)
        };
        let spans = caret.map(|(x, y)| ([x, x + CARET_WIDTH], [y, y + self.line_height]));
        [
            shift(offset[0], view[0], spans.map(|(x, _)| x), [left, right]),
            shift(offset[1], view[1], spans.map(|(_, y)| y), [0.0, bottom]),
        ]
    }

    /// The vertical offset after a wheel delta, kept from the top of the text
    /// to the point where its end is at the bottom of a box `view` high.
    pub(crate) fn scroll_y(&self, offset: f32, dy: f32, view: f32) -> f32 {
        (offset + dy).clamp(0.0, (self.bottom() - view).max(0.0))
    }

    /// The line the caret is on. At a soft wrap the index belongs to both
    /// lines; the later one is where typing continues.
    fn line_of(&self, index: usize) -> usize {
        self.lines
            .iter()
            .rposition(|l| l.start <= index)
            .unwrap_or(0)
    }

    /// Position of the caret at `index`: x, and the line's top.
    fn position(&self, index: usize) -> (f32, f32) {
        let Some(line) = self.lines.get(self.line_of(index)) else {
            return (0.0, 0.0);
        };
        (line.x_of(index), line.top)
    }

    pub(crate) fn line_start(&self, index: usize) -> usize {
        self.lines.get(self.line_of(index)).map_or(0, |l| l.start)
    }

    pub(crate) fn line_end(&self, index: usize) -> usize {
        self.lines.get(self.line_of(index)).map_or(0, |l| l.end)
    }

    /// The index one line up at the same x; the start on the first line.
    pub(crate) fn above(&self, index: usize) -> usize {
        match self.line_of(index).checked_sub(1) {
            Some(line) => self.lines[line].index_at(self.position(index).0),
            None => 0,
        }
    }

    /// The index one line down at the same x; the end on the last line.
    pub(crate) fn below(&self, index: usize) -> usize {
        match self.lines.get(self.line_of(index) + 1) {
            Some(line) => line.index_at(self.position(index).0),
            None => self.lines.last().map_or(0, |l| l.end),
        }
    }

    /// The index nearest a point relative to the text origin.
    pub(crate) fn index_at(&self, x: f32, y: f32) -> usize {
        self.lines
            .iter()
            .find(|l| y < l.top + l.height)
            .or(self.lines.last())
            .map_or(0, |l| l.index_at(x))
    }
}

impl Line {
    /// x of the caret at `index`; inside a ligature or cluster, the edge
    /// before it.
    fn x_of(&self, index: usize) -> f32 {
        self.stops
            .iter()
            .rev()
            .find(|(i, _)| *i <= index)
            .unwrap_or(&self.stops[0])
            .1
    }

    fn index_at(&self, x: f32) -> usize {
        self.stops
            .iter()
            .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
            .map_or(self.start, |(index, _)| *index)
    }
}

/// What to paint for a selection, relative to the text's origin.
pub(crate) struct CaretGeometry {
    pub(crate) caret: (f32, f32),
    /// A box (x, y, width, height) per line the selection covers.
    pub(crate) selection: Vec<[f32; 4]>,
}

pub(crate) fn caret_geometry(
    lines: &InputLines,
    caret: usize,
    selection: Option<(usize, usize)>,
) -> CaretGeometry {
    let spans = |(start, end): (usize, usize)| {
        lines
            .lines
            .iter()
            .filter(move |l| l.start < end && l.end > start)
            .map(move |l| {
                let (a, b) = (l.x_of(start.max(l.start)), l.x_of(end.min(l.end)));
                [a.min(b), l.top, (b - a).abs(), l.height]
            })
            .collect()
    };
    CaretGeometry {
        caret: lines.position(caret),
        selection: selection.map(spans).unwrap_or_default(),
    }
}
