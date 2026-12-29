//! Laying out, measuring and recycling paragraphs, with the bundled fonts.

use cosmic_text::LayoutRun;

use super::cache::text_key;
use super::fonts::bundled_fonts;
use super::*;
use crate::paint::color::Color;

fn style() -> TextStyle {
    TextStyle {
        font_size: 16.0,
        weight: 400,
        line_height: None,
        color: Color([0.0, 0.0, 0.0, 1.0]),
        paragraph: Paragraph::default(),
        fit: None,
    }
}

fn run(at: usize, len: usize, argb: u32) -> TextRun {
    TextRun {
        at,
        len,
        size: 16.0,
        weight: 400,
        argb,
        ..TextRun::default()
    }
}

fn aligned(align: TextAlign) -> TextStyle {
    TextStyle {
        paragraph: Paragraph {
            align,
            ..Paragraph::default()
        },
        ..style()
    }
}

fn limited(max_lines: usize, ellipsis: EllipsisAt) -> TextStyle {
    TextStyle {
        paragraph: Paragraph {
            max_lines,
            ellipsis,
            ..Paragraph::default()
        },
        ..style()
    }
}

/// The left edge of the first glyph at `width`.
fn first_x(style: TextStyle, text: &str, width: f32) -> f32 {
    let mut fs = bundled_fonts();
    let mut block = TextCache::default().make_block(&mut fs, text, style, &[]);
    block.buffer.set_size(Some(width), None);
    block.buffer.shape_until_scroll(&mut fs, false);
    let x = block.buffer.layout_runs().next().expect("a line").glyphs[0].x;
    x
}

#[test]
fn a_text_that_fits_its_box_shrinks_no_more_than_it_has_to() {
    let mut fonts = bundled_fonts();
    let mut cache = TextCache::default();
    let text = "A title that is too long for its line";
    let style = |min_scale| TextStyle {
        fit: Some(Fit {
            min_scale,
            min_size: 4.0,
        }),
        ..limited(1, EllipsisAt::Tail)
    };
    let runs = [run(0, 8, 0), run(8, text.len() - 8, 0)];
    let mut fit = |min_scale, room| {
        let (style, runs) = cache.fit(&mut fonts, text, style(min_scale), &runs, room);
        assert!(runs.iter().all(|run| run.size == style.font_size));
        let mut block = cache.make_block(&mut fonts, text, style, &runs);
        let size = measure_block(&mut block, &mut fonts, room[0]);
        (style.font_size, size)
    };
    let any_height = f32::INFINITY;
    assert_eq!(fit(0.0, [1000.0, any_height]).0, 16.0);
    let (size, (width, height)) = fit(0.0, [150.0, any_height]);
    assert!(
        size < 16.0 && (140.0..=150.0).contains(&width),
        "{size} {width}"
    );
    // Drawn in the box measured for it, it stays as it is.
    assert_eq!(fit(0.0, [width, height]).0, size);
    // Another box with the same text does not change that.
    assert_eq!(fit(0.0, [1000.0, any_height]).0, 16.0);
    assert_eq!(fit(0.0, [150.0, any_height]).0, size);
    assert_eq!(fit(0.0, [1000.0, any_height]).0, 16.0);
    // The height counts too, and the least scale and size are kept.
    assert!(fit(0.0, [150.0, height / 2.0]).0 < size);
    assert_eq!(fit(0.9, [20.0, any_height]).0, 16.0 * 0.9);
    assert_eq!(fit(0.0, [2.0, any_height]).0, 4.0);
}

#[test]
fn text_align_moves_the_line_inside_its_box() {
    let mut fs = bundled_fonts();
    let mut block = TextCache::default().make_block(&mut fs, "hello", style(), &[]);
    let (w, _) = measure_block(&mut block, &mut fs, 300.0);
    assert_eq!(first_x(aligned(TextAlign::Natural), "hello", 300.0), 0.0);
    assert_eq!(first_x(aligned(TextAlign::Left), "hello", 300.0), 0.0);
    let center = first_x(aligned(TextAlign::Center), "hello", 300.0);
    assert!((center - (300.0 - w) / 2.0).abs() < 1.0, "center {center}");
    let right = first_x(aligned(TextAlign::Right), "hello", 300.0);
    assert!((right - (300.0 - w)).abs() < 1.0, "right {right}");
}

#[test]
fn alignment_does_not_change_the_measured_size() {
    let mut fs = bundled_fonts();
    let mut cache = TextCache::default();
    let mut size = |align| {
        let mut block = cache.make_block(&mut fs, "hello", aligned(align), &[]);
        measure_block(&mut block, &mut fs, 300.0)
    };
    let natural = size(TextAlign::Natural);
    for align in [TextAlign::Center, TextAlign::Right, TextAlign::Justify] {
        assert_eq!(size(align), natural, "{align:?}");
    }
}

#[test]
fn number_of_lines_limits_wrapped_and_broken_text() {
    let mut fs = bundled_fonts();
    let mut cache = TextCache::default();
    let mut height = |text: &str, style| {
        let mut block = cache.make_block(&mut fs, text, style, &[]);
        let (w, h) = measure_block(&mut block, &mut fs, 80.0);
        assert!(w <= 80.0, "{text:?} is {w} wide");
        (h, block.visible_lines().count())
    };
    let line = height("one", style()).0;
    let wrapped = "one two three four five six seven eight nine ten";
    assert!(height(wrapped, style()).0 > 2.0 * line);
    for ellipsis in [
        EllipsisAt::Nowhere,
        EllipsisAt::Head,
        EllipsisAt::Middle,
        EllipsisAt::Tail,
    ] {
        assert_eq!(
            height(wrapped, limited(1, ellipsis)).0,
            line,
            "{ellipsis:?}"
        );
    }
    // Each source line is limited on its own by cosmic-text.
    let (h, lines) = height("a\nb\nc", limited(2, EllipsisAt::Tail));
    assert!((h - 2.0 * line).abs() <= 1.0);
    assert_eq!(lines, 2);
    assert_eq!(height("a", limited(2, EllipsisAt::Tail)).1, 1);
}

#[test]
fn a_truncated_last_line_starts_at_the_edge() {
    let mut fs = bundled_fonts();
    let mut cache = TextCache::default();
    let text = "one two three four five six seven eight nine ten";
    for (align, edge) in [(TextAlign::Left, 0.0), (TextAlign::Natural, 0.0)] {
        let style = TextStyle {
            paragraph: Paragraph {
                align,
                max_lines: 2,
                ellipsis: EllipsisAt::Tail,
                ..Paragraph::default()
            },
            ..style()
        };
        let mut block = cache.make_block(&mut fs, text, style, &[]);
        measure_block(&mut block, &mut fs, 80.0);
        let lines: Vec<_> = block.visible_lines().collect();
        assert_eq!(lines.len(), 2);
        let first = |line: &LayoutRun<'_>| {
            let shift = block.line_shift(line);
            line.glyphs
                .iter()
                .find(|g| !line.text[g.start..g.end].trim().is_empty())
                .map(|g| g.x + shift)
        };
        assert_eq!(first(&lines[0]), Some(edge));
        assert!((first(&lines[1]).unwrap() - edge).abs() < 0.01);
    }
}

#[test]
fn decorations_follow_the_glyphs() {
    let mut fs = bundled_fonts();
    let mut cache = TextCache::default();
    let mut under = run(6, 5, 0xFF00_0000);
    under.deco = 1;
    let runs = [run(0, 6, 0xFF00_0000), under];
    let mut block = cache.make_block(&mut fs, "plain under", style(), &runs);
    assert!(block.is_decorated());
    let lines = block.decorations(&mut fs, 300.0);
    assert_eq!(lines.len(), 1);
    let [x, y, w, h] = lines[0].rect;
    assert!(x > 20.0 && w > 20.0 && h >= 1.0, "{:?}", lines[0].rect);
    // Under the baseline, inside the 19.4 px line.
    assert!(y > 11.0 && y < 19.4, "y {y}");
}

#[test]
fn key_is_stable_for_identical_text_and_style() {
    assert!(text_key("hi", &style(), &[]) == text_key("hi", &style(), &[]));
}

#[test]
fn key_separates_content_size_and_run_color() {
    let base = text_key("hi", &style(), &[]);
    assert!(base != text_key("ho", &style(), &[]), "content");
    let bigger = TextStyle {
        font_size: 20.0,
        ..style()
    };
    assert!(base != text_key("hi", &bigger, &[]), "font size");
    let plain = text_key("hi", &style(), &[run(0, 2, 0)]);
    let wide = TextRun {
        letter_spacing: 2.0,
        ..run(0, 2, 0)
    };
    assert!(plain != text_key("hi", &style(), &[wide]), "letter spacing");
}

#[test]
fn a_new_span_color_keeps_the_shaped_text() {
    let mut fs = bundled_fonts();
    let mut runs = [run(0, 6, 0xFF00_0000), run(6, 5, 0xFFFF_0000)];
    let mut block = TextCache::default().make_block(&mut fs, "plain red", style(), &[]);
    assert!(!block.restyle("plain spans", &style(), &runs));
    block = TextCache::default().make_block(&mut fs, "plain spans", style(), &runs);
    runs[1].argb = 0xFF00_00FF;
    assert!(block.restyle("plain spans", &style(), &runs));
    block.buffer.shape_until_scroll(&mut fs, false);
    let line = block.buffer.layout_runs().next().expect("a line");
    let color = |i: usize| block.run_color(block.run(&line.glyphs[i])).0;
    assert_eq!(color(0), style().color.0, "the paragraph's own");
    assert_eq!(color(10), [0.0, 0.0, 1.0, 1.0]);
}

#[test]
fn a_span_with_a_background_gets_a_box_the_height_of_its_line() {
    let mut fs = bundled_fonts();
    let marked = TextRun {
        background: 0xFFFF_FF00,
        ..run(6, 6, 0)
    };
    let runs = [run(0, 6, 0), marked];
    let mut block = TextCache::default().make_block(&mut fs, "plain marked", style(), &runs);
    let boxes = block.decorations(&mut fs, 300.0);
    assert_eq!(boxes.len(), 1);
    let [x, y, w, h] = boxes[0].rect;
    assert!(x > 20.0 && w > 30.0, "{:?}", boxes[0].rect);
    assert!(y == 0.0 && (h - 16.0 * INTER_LINE).abs() < 0.1);
    assert_eq!(boxes[0].color.0, [1.0, 1.0, 0.0, 1.0]);
}

/// Inter's ascent and descent, for a font size of 1.
const INTER_LINE: f32 = 1.21;

#[test]
fn a_line_is_as_tall_as_its_biggest_font_unless_the_app_says() {
    let mut fs = bundled_fonts();
    let mut cache = TextCache::default();
    let mut height = |style: TextStyle, sizes: [f32; 2]| {
        let [mut a, mut b] = [run(0, 4, 0), run(4, 4, 0)];
        [a.size, b.size] = sizes;
        let mut block = cache.make_block(&mut fs, "one two ", style, &[a, b]);
        measure_lines(&mut block, &mut fs, 300.0)[0].rect[3]
    };
    for (sizes, biggest) in [
        ([16.0, 10.0], 16.0),
        ([16.0, 40.0], 40.0),
        ([9.0, 9.0], 9.0),
    ] {
        let line = height(style(), sizes);
        assert!(
            (line - biggest * INTER_LINE).abs() < 0.1,
            "{sizes:?}: {line}"
        );
    }
    let fixed = TextStyle {
        line_height: Some(30.0),
        ..style()
    };
    assert_eq!(height(fixed, [16.0, 40.0]), 30.0);
}

/// "see <view> here", with a view of the given size.
fn with_view(size: [f32; 2]) -> (String, [TextRun; 3]) {
    let view = TextRun {
        attachment: Some(size),
        ..run(4, 3, 0)
    };
    let text = format!("see {ATTACHMENT} here");
    (text, [run(0, 4, 0), view, run(7, 5, 0)])
}

#[test]
fn a_view_takes_its_width_and_stands_on_the_baseline() {
    let mut fs = bundled_fonts();
    let mut cache = TextCache::default();
    let mut lay_out = |size, style: TextStyle| {
        let (text, runs) = with_view(size);
        let mut block = cache.make_block(&mut fs, &text, style, &runs);
        let measured = measure_block(&mut block, &mut fs, 300.0);
        let places = place_attachments(&mut block, &mut fs, 300.0);
        let lines = measure_lines(&mut block, &mut fs, 300.0);
        assert_eq!((places.len(), lines.len()), (1, 1));
        (measured, places[0].expect("shown"), lines[0].baseline)
    };
    let ((narrow, line), [x, y], baseline) = lay_out([10.0, 8.0], style());
    assert_eq!(line, 20.0, "a small view leaves the line as it is");
    assert!(x > 20.0 && (y + 8.0 - baseline).abs() < 0.01);

    let ((wide, tall), [at, y], baseline) = lay_out([50.0, 40.0], style());
    assert!((wide - narrow - 40.0).abs() <= 1.0, "{narrow} to {wide}");
    assert_eq!(at, x);
    assert!(y.abs() < 0.01 && (baseline - 40.0).abs() < 0.01);
    assert!((43.0..50.0).contains(&tall), "room for descenders: {tall}");

    let fixed = TextStyle {
        line_height: Some(24.0),
        ..style()
    };
    assert_eq!(lay_out([50.0, 40.0], fixed).0 .1, 24.0);
}

#[test]
fn a_tall_view_moves_only_the_lines_after_it() {
    let mut fs = bundled_fonts();
    let (text, mut runs) = with_view([60.0, 50.0]);
    let text = format!("{text} and more words");
    runs[2].len += 15;
    let mut block = TextCache::default().make_block(&mut fs, &text, style(), &runs);
    let lines = measure_lines(&mut block, &mut fs, 90.0);
    let joined: String = lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(joined, text);
    for pair in lines.windows(2) {
        let [_, y, _, height] = pair[0].rect;
        assert!((y + height - pair[1].rect[1]).abs() < 0.01);
    }
    let tall = lines.iter().filter(|line| line.rect[3] > 50.0).count();
    assert_eq!(tall, 1);
    let height = measure_block(&mut block, &mut fs, 90.0).1;
    let last = lines.last().unwrap().rect;
    assert_eq!(height, (last[1] + last[3]).ceil());
}

#[test]
fn a_view_past_the_line_limit_is_cut_off() {
    let mut fs = bundled_fonts();
    let (text, runs) = with_view([60.0, 10.0]);
    let mut places = |style, width| {
        let mut block = TextCache::default().make_block(&mut fs, &text, style, &runs);
        place_attachments(&mut block, &mut fs, width)
    };
    assert!(places(style(), 70.0)[0].is_some());
    assert_eq!(places(limited(1, EllipsisAt::Tail), 70.0), [None]);
    assert!(places(limited(1, EllipsisAt::Tail), 300.0)[0].is_some());
}

#[test]
fn lines_report_their_text_with_its_breaks() {
    let mut fs = bundled_fonts();
    let mut block = TextCache::default().make_block(&mut fs, "one\n\ntwo", style(), &[]);
    let lines = measure_lines(&mut block, &mut fs, 300.0);
    let texts: Vec<_> = lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, ["one\n", "\n", "two"]);
    let line = &lines[0];
    assert!(line.x_height > 5.0 && line.cap_height > line.x_height);
    assert!(line.baseline > line.cap_height && line.baseline < line.rect[3]);
}

#[test]
fn recycled_block_keeps_its_measure_memo() {
    let mut fs = bundled_fonts();
    let mut cache = TextCache::default();
    let mut block = cache.make_block(&mut fs, "hello", style(), &[]);
    let first = measure_block(&mut block, &mut fs, 200.0);
    cache.put_block(block);

    let mut again = cache.make_block(&mut fs, "hello", style(), &[]);
    assert_eq!(again.measure_memo.len(), 1, "memo survives recycling");
    assert_eq!(measure_block(&mut again, &mut fs, 200.0), first);
}

#[test]
fn a_block_keeps_only_its_own_shaping_inputs() {
    let mut fs = bundled_fonts();
    let mut cache = TextCache::default();
    let mut block = cache.make_block(&mut fs, "hello", style(), &[]);
    assert!(block.restyle("hello", &style(), &[]));
    assert!(!block.restyle("hello!", &style(), &[]));
    let bigger = TextStyle {
        font_size: 18.0,
        ..style()
    };
    assert!(!block.restyle("hello", &bigger, &[]));
    assert!(!block.restyle("hello", &aligned(TextAlign::Center), &[]));
    assert_eq!(block.content(), "hello");
}

#[test]
fn cache_stays_bounded_under_many_distinct_paragraphs() {
    let mut fs = bundled_fonts();
    let mut cache = TextCache::default();
    for i in 0..1100 {
        let text = format!("paragraph {i}");
        let block = cache.make_block(&mut fs, &text, style(), &[]);
        cache.put_block(block);
    }
    assert!(cache.len <= 1024, "cache holds {} entries", cache.len);
}
