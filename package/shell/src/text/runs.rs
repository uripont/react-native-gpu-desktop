//! The styled spans of a paragraph: one run per nested <Text>, as the
//! mounting and measurement callbacks deliver them.

use std::collections::HashSet;
use std::sync::Mutex;

/// One styled span of a paragraph: a nested <Text>'s own attributes over
/// a byte range of the flattened string (Fabric's AttributedString
/// fragments, one run each). A paragraph with no nesting and nothing
/// beyond a size, a weight and a color carries no runs at all.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextRun {
    /// Byte offset and length into the block's content.
    pub at: usize,
    pub len: usize,
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
    pub argb: u32,
    /// RN letterSpacing in logical px (cosmic-text takes tracking in EM).
    pub letter_spacing: f32,
    /// textDecorationLine: bit 0 underline, bit 1 line-through.
    pub deco: u8,
    /// textDecorationColor; 0 for the text's own.
    pub deco_argb: u32,
    pub family: FontFamily,
    /// RN `fontVariant`, as React Native's `FontVariant` bits.
    pub variant: u32,
    /// The span's own background; 0 for none.
    pub background: u32,
    pub shadow: Option<TextShadow>,
    /// The size of the view or image this run stands for; its text is one
    /// U+FFFC character.
    pub attachment: Option<[f32; 2]>,
}

/// RN `textShadowColor`, `textShadowOffset` and `textShadowRadius`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextShadow {
    pub argb: u32,
    pub offset: [f32; 2],
    pub radius: f32,
}

/// RN `fontFamily`: the name the app asked for, or the app's default font.
/// Names are interned, so runs stay `Copy`; an app uses a handful.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FontFamily(Option<&'static str>);

impl FontFamily {
    pub fn named(name: &str) -> Self {
        static NAMES: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
        // iOS's name for its default font.
        if name.is_empty() || name == "System" {
            return Self::default();
        }
        let mut names = NAMES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let names = names.get_or_insert_with(HashSet::new);
        if let Some(known) = names.get(name) {
            return Self(Some(known));
        }
        let name: &'static str = Box::leak(name.into());
        names.insert(name);
        Self(Some(name))
    }

    pub fn name(self) -> Option<&'static str> {
        self.0
    }
}

/// The OpenType features `fontVariant` turns on: bit n of React Native's
/// `FontVariant` is the nth name here.
pub(super) fn variant_features(variant: u32) -> cosmic_text::FontFeatures {
    const TAGS: [&[u8; 4]; 25] = [
        b"smcp", b"onum", b"lnum", b"tnum", b"pnum", b"ss01", b"ss02", b"ss03", b"ss04", b"ss05",
        b"ss06", b"ss07", b"ss08", b"ss09", b"ss10", b"ss11", b"ss12", b"ss13", b"ss14", b"ss15",
        b"ss16", b"ss17", b"ss18", b"ss19", b"ss20",
    ];
    let mut features = cosmic_text::FontFeatures::new();
    for (i, tag) in TAGS.iter().enumerate() {
        if variant & (2 << i) != 0 {
            features.enable(cosmic_text::FeatureTag::new(tag));
        }
    }
    features
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_family_name_is_interned_and_system_is_the_default() {
        let a = FontFamily::named("Menlo");
        assert_eq!(a, FontFamily::named(&String::from("Menlo")));
        assert_eq!(a.name(), Some("Menlo"));
        assert_eq!(FontFamily::named("System"), FontFamily::default());
        assert_eq!(FontFamily::named(""), FontFamily::default());
    }

    #[test]
    fn variants_map_to_opentype_features() {
        // TabularNums | StylisticOne.
        let features = variant_features((1 << 4) | (1 << 6)).features;
        let tags: Vec<_> = features.iter().map(|f| f.tag.as_bytes()).collect();
        assert_eq!(tags, [b"tnum", b"ss01"]);
        assert!(variant_features(0).features.is_empty());
    }
}
