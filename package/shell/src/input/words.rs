//! Word boundaries for word moves, word deletes and double clicks, from the
//! Unicode word segmentation. A word is a segment holding a letter or a
//! digit; spaces, punctuation and emoji are segments of their own, which
//! word moves step over. Ideographs break one per character.

use unicode_segmentation::UnicodeSegmentation;

/// Whether a segment is a word rather than spaces, punctuation or emoji.
fn is_word(segment: &str) -> bool {
    segment.chars().any(char::is_alphanumeric)
}

/// Byte ranges of the text's segments, in order.
fn segments(text: &str) -> Vec<(usize, usize)> {
    text.split_word_bound_indices()
        .map(|(start, segment)| (start, start + segment.len()))
        .collect()
}

/// Where a move to the left from `caret` lands: the start of the nearest
/// word that begins before it.
pub(super) fn prev_word_start(text: &str, caret: usize) -> usize {
    text.split_word_bound_indices()
        .filter(|(start, segment)| *start < caret && is_word(segment))
        .map(|(start, _)| start)
        .next_back()
        .unwrap_or(0)
}

/// Where a move to the right from `caret` lands: the end of the nearest
/// word that ends after it, as on macOS and in GTK.
pub(super) fn next_word_end(text: &str, caret: usize) -> usize {
    text.split_word_bound_indices()
        .find(|(start, segment)| start + segment.len() > caret && is_word(segment))
        .map_or(text.len(), |(start, segment)| start + segment.len())
}

/// The segment a double click lands on, as a byte range: a word, or the
/// run of spaces or punctuation it is in. A point past the end takes the
/// last segment.
pub(super) fn segment_at(text: &str, index: usize) -> (usize, usize) {
    let spans = segments(text);
    spans
        .iter()
        .find(|(_, end)| index < *end)
        .or(spans.last())
        .copied()
        .unwrap_or((0, 0))
}
