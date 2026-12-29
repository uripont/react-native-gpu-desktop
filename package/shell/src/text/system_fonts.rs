//! The operating system's fonts, for what the app's own fonts lack: a
//! character none of them has (emoji, another script), or a `fontFamily`
//! the app does not ship. Nothing here runs until a paragraph needs it, so
//! an app whose fonts cover its text never scans the system's.
//!
//! Only the families that are used join the app's font database. Text the
//! app's fonts cover therefore looks the same on every machine.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use cosmic_text::fontdb::{Database, FaceInfo, Language, Style, ID};
use cosmic_text::skrifa::{FontRef, MetadataProvider};
use cosmic_text::{Fallback, FontSystem, PlatformFallback};
use unicode_script::{Script, UnicodeScript};

use super::runs::FontFamily;
use crate::platform::{self, EMOJI_FAMILY};

/// Covers every character with a placeholder glyph.
const LAST_RESORT: &str = ".LastResort";

/// Which loaded font to try when the first lacks a character. The database
/// holds the app's fonts and the system families [`SystemFonts`] chose, so
/// the script's usual family goes first and then whatever is there.
pub(super) struct ChosenFonts;

impl Fallback for ChosenFonts {
    fn common_fallback(&self) -> &[&'static str] {
        &[]
    }

    fn forbidden_fallback(&self) -> &[&'static str] {
        &[LAST_RESORT]
    }

    fn script_fallback(&self, script: Script, _locale: &str) -> &[&'static str] {
        script_families(script)
    }
}

fn script_families(script: Script) -> &'static [&'static str] {
    let own = if script == Script::Han {
        platform::han_families(han_locale())
    } else {
        None
    };
    own.unwrap_or_else(|| PlatformFallback.script_fallback(script, han_locale()))
}

/// The system's language as cosmic-text's tables spell it: it decides
/// which regional shapes Han characters take.
fn han_locale() -> &'static str {
    static LOCALE: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    LOCALE.get_or_init(|| han_locale_of(&sys_locale::get_locale().unwrap_or_default()))
}

fn han_locale_of(locale: &str) -> &'static str {
    let has = |part| locale.split(['-', '_']).any(|p| p == part);
    match locale.get(..2) {
        Some("ja") => "ja",
        Some("ko") => "ko",
        Some("zh") if has("HK") => "zh-HK",
        Some("zh") if has("TW") || has("Hant") => "zh-TW",
        _ => "zh-CN",
    }
}

/// How the shaper has to ask for a family.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Resolved {
    /// None for the app's default font.
    pub family: Option<&'static str>,
    /// Set when the app named one face ("Inter-Bold") and not a family.
    pub face: Option<(u16, Style)>,
}

#[derive(Default)]
pub(super) struct SystemFonts {
    /// Every font installed, scanned on first use. Metadata only.
    installed: Option<Database>,
    /// Characters already looked up, found or not.
    checked: HashSet<char>,
    /// The families added so far, and their faces in the loaded fonts.
    added: HashSet<String>,
    added_faces: HashSet<ID>,
    families: HashMap<FontFamily, Resolved>,
}

impl SystemFonts {
    /// Adds the system fonts that have the characters of `text` no loaded
    /// font has.
    pub fn cover(&mut self, fonts: &mut FontSystem, text: &str) {
        for ch in text.chars() {
            if ch.is_control() || is_invisible(ch) || !self.checked.insert(ch) {
                continue;
            }
            // Only the app's own: a system font added for one script may
            // cover another that has a better one.
            if self.app_fonts_have(fonts.db(), ch) {
                continue;
            }
            if is_emoji(ch) && self.emoji_font_has(fonts, ch) {
                continue;
            }
            match self.family_with(ch) {
                Some(family) => self.add(fonts, &family),
                None => log::debug!("no installed font has {ch:?}"),
            }
        }
    }

    fn app_fonts_have(&self, db: &Database, ch: char) -> bool {
        db.faces()
            .filter(|face| !self.added_faces.contains(&face.id))
            .any(|face| covers(db, face.id, ch))
    }

    /// The family to shape with for a `fontFamily`, added from the system
    /// when the app does not ship it.
    pub fn resolve(&mut self, fonts: &mut FontSystem, wanted: FontFamily) -> Resolved {
        let default = Resolved {
            family: None,
            face: None,
        };
        let Some(name) = wanted.name() else {
            return default;
        };
        if let Some(known) = self.families.get(&wanted) {
            return *known;
        }
        let resolved = generic_family(name)
            .iter()
            .find_map(|name| {
                lookup(fonts.db(), name).or_else(|| {
                    let found = lookup(self.installed(), name)?;
                    self.add(fonts, found.family?);
                    Some(found)
                })
            })
            .unwrap_or_else(|| {
                if !matches!(name, "sans-serif" | "system-ui") {
                    log::warn!("no font family {name:?}; using the default font");
                }
                default
            });
        self.families.insert(wanted, resolved);
        resolved
    }

    /// Adds the font in `file`, one of the app's own, as the family `name`,
    /// whatever the file calls it.
    pub fn add_named(
        &mut self,
        fonts: &mut FontSystem,
        name: &str,
        file: Vec<u8>,
    ) -> Result<(), String> {
        let mut db = Database::new();
        db.load_font_data(file);
        let face = db.faces().next().ok_or("not a font")?.clone();
        let wanted = FontFamily::named(name);
        let resolved = Resolved {
            family: wanted.name(),
            // The only one of its family, whatever weight a style asks for.
            face: Some((face.weight.0, face.style)),
        };
        fonts.db_mut().push_face_info(FaceInfo {
            families: vec![(name.to_owned(), Language::English_UnitedStates)],
            ..face
        });
        self.families.insert(wanted, resolved);
        // It may have what no font had.
        self.checked.clear();
        Ok(())
    }

    fn installed(&mut self) -> &Database {
        self.installed.get_or_insert_with(|| {
            let start = std::time::Instant::now();
            let mut db = Database::new();
            db.load_system_fonts();
            log::info!("scanned {} system fonts in {:?}", db.len(), start.elapsed());
            db
        })
    }

    /// Adds the installed faces of `family` to the loaded ones.
    fn add(&mut self, fonts: &mut FontSystem, family: &str) {
        if self.added.contains(family) {
            return;
        }
        let faces = faces_of(self.installed(), family);
        self.add_faces(fonts, family, faces);
    }

    fn add_faces(&mut self, fonts: &mut FontSystem, family: &str, faces: Vec<FaceInfo>) {
        log::info!("using the system font {family} ({} faces)", faces.len());
        self.added.insert(family.to_string());
        let db = fonts.db_mut();
        for face in faces {
            self.added_faces.insert(db.push_face_info(face));
        }
    }

    /// Whether the system's emoji font has `ch`. The font is loaded from
    /// its own file, so emoji alone never cost a scan.
    fn emoji_font_has(&mut self, fonts: &mut FontSystem, ch: char) -> bool {
        self.load_emoji_font(fonts);
        let db = fonts.db();
        db.faces()
            .filter(|face| is_family(face, EMOJI_FAMILY))
            .any(|face| covers(db, face.id, ch))
    }

    fn load_emoji_font(&mut self, fonts: &mut FontSystem) {
        if self.added.contains(EMOJI_FAMILY) {
            return;
        }
        let mut db = Database::new();
        let faces = match platform::emoji_font_path().map(|path| db.load_font_file(path)) {
            Some(Ok(())) => faces_of(&db, EMOJI_FAMILY),
            _ => faces_of(self.installed(), EMOJI_FAMILY),
        };
        self.add_faces(fonts, EMOJI_FAMILY, faces);
    }

    /// The parts of `text` to draw as color emoji even where the app's
    /// fonts have a plain glyph: a character followed by the emoji
    /// variation selector. Loads the emoji font when there are any.
    pub fn emoji_parts(&mut self, fonts: &mut FontSystem, text: &str) -> Vec<Range<usize>> {
        let mut parts: Vec<Range<usize>> = Vec::new();
        let mut before = 0..0;
        for (at, ch) in text.char_indices() {
            if ch == EMOJI_SELECTOR && !before.is_empty() {
                parts.push(before.start..at + ch.len_utf8());
            }
            // A digit's emoji form is a keycap, which its own mark selects.
            before = if ch.is_ascii() {
                0..0
            } else {
                at..at + ch.len_utf8()
            };
        }
        if !parts.is_empty() {
            self.load_emoji_font(fonts);
        }
        parts
    }

    /// The installed family to draw `ch` with: the usual one for its
    /// script, else any that has it, plain and regular first.
    fn family_with(&mut self, ch: char) -> Option<String> {
        let db = self.installed();
        let usual = script_families(ch.script())
            .iter()
            .chain(PlatformFallback.common_fallback());
        for family in usual {
            let mut faces = db.faces().filter(|face| is_family(face, family));
            if faces.any(|face| covers(db, face.id, ch)) {
                return Some((*family).to_string());
            }
        }
        db.faces()
            .filter(|face| !is_family(face, LAST_RESORT) && covers(db, face.id, ch))
            .min_by_key(|face| {
                (
                    face.style != Style::Normal,
                    face.weight.0.abs_diff(400),
                    face.monospaced,
                )
            })
            .and_then(|face| Some(face.families.first()?.0.clone()))
    }
}

fn faces_of(db: &Database, family: &str) -> Vec<FaceInfo> {
    db.faces()
        .filter(|face| is_family(face, family))
        .cloned()
        .collect()
}

fn is_family(face: &FaceInfo, family: &str) -> bool {
    face.families.iter().any(|(name, _)| name == family)
}

fn covers(db: &Database, face: ID, ch: char) -> bool {
    db.with_face_data(face, |data, index| {
        FontRef::from_index(data, index).is_ok_and(|font| font.charmap().map(ch).is_some())
    })
    .unwrap_or(false)
}

/// A family by its name, or by the PostScript name of one of its faces, as
/// iOS accepts both.
fn lookup(db: &Database, name: &str) -> Option<Resolved> {
    let interned = |family: &str| FontFamily::named(family).name();
    let same = |other: &str| other.eq_ignore_ascii_case(name);
    for face in db.faces() {
        if let Some((family, _)) = face.families.iter().find(|(family, _)| same(family)) {
            return Some(Resolved {
                family: interned(family),
                face: None,
            });
        }
    }
    let face = db.faces().find(|face| same(&face.post_script_name))?;
    Some(Resolved {
        family: interned(&face.families.first()?.0),
        face: Some((face.weight.0, face.style)),
    })
}

/// The families a generic CSS or Android name stands for, best first; any
/// other name stands for itself.
fn generic_family(name: &str) -> Vec<&str> {
    let list: &[&str] = match name {
        "sans-serif" | "system-ui" => &[],
        "monospace" | "ui-monospace" => &[
            "Menlo",
            "Consolas",
            "DejaVu Sans Mono",
            "Liberation Mono",
            "Noto Sans Mono",
            "Courier New",
        ],
        "serif" | "ui-serif" => &[
            "Georgia",
            "Times New Roman",
            "DejaVu Serif",
            "Liberation Serif",
            "Noto Serif",
        ],
        _ => return vec![name],
    };
    list.to_vec()
}

/// Asks for the color form of the character before it.
const EMOJI_SELECTOR: char = '\u{FE0F}';

/// Characters that only steer shaping: joiners, variation selectors,
/// direction marks and tags. Fonts need no glyph for them.
fn is_invisible(ch: char) -> bool {
    matches!(ch,
        // The last one is the character a view in the text stands for.
        '\u{00AD}' | '\u{034F}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFFC}'
        | '\u{E0000}'..='\u{E0FFF}')
}

fn is_emoji(ch: char) -> bool {
    matches!(ch,
        '\u{20E3}' | '\u{2300}'..='\u{23FF}' | '\u{2600}'..='\u{27BF}'
        | '\u{2B00}'..='\u{2BFF}' | '\u{1F000}'..='\u{1FAFF}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::fonts::bundled_fonts;

    /// System fonts replaced by the bundled ones, so tests scan nothing.
    fn system() -> SystemFonts {
        let (_, db) = bundled_fonts().into_locale_and_db();
        SystemFonts {
            installed: Some(db),
            ..SystemFonts::default()
        }
    }

    #[test]
    fn text_the_app_fonts_cover_never_scans_the_system() {
        let mut fonts = bundled_fonts();
        let faces = fonts.db().len();
        let mut system = SystemFonts::default();
        system.cover(&mut fonts, "Plain text, é, Ж, Ω and 1\u{200D}\u{FE0F}\n");
        assert!(system.installed.is_none());
        assert_eq!(fonts.db().len(), faces);
    }

    #[test]
    fn a_missing_family_joins_the_loaded_fonts_once() {
        let (locale, _) = bundled_fonts().into_locale_and_db();
        let mut fonts = FontSystem::new_with_locale_and_db(locale, Database::new());
        let mut system = system();
        let inter = FontFamily::named("inter");
        let resolved = system.resolve(&mut fonts, inter);
        assert_eq!(resolved.family, Some("Inter"));
        assert_eq!(resolved.face, None);
        let faces = fonts.db().len();
        assert!(faces >= 2, "regular and bold");
        assert_eq!(system.resolve(&mut fonts, inter), resolved);
        system.cover(&mut fonts, "abc");
        assert_eq!(fonts.db().len(), faces);
    }

    #[test]
    fn a_postscript_name_picks_its_face() {
        let mut fonts = bundled_fonts();
        let bold = system().resolve(&mut fonts, FontFamily::named("Inter-Bold"));
        assert_eq!(bold.family, Some("Inter"));
        assert_eq!(bold.face, Some((700, Style::Normal)));
    }

    #[test]
    fn a_font_loaded_later_goes_by_the_name_the_app_gave_it() {
        let mut fonts = bundled_fonts();
        let mut system = system();
        let icons = FontFamily::named("my-icons");
        assert_eq!(system.resolve(&mut fonts, icons).family, None);
        let file = include_bytes!("../../../assets/fonts/Inter-Bold.ttf").to_vec();
        system.add_named(&mut fonts, "my-icons", file).unwrap();
        let resolved = system.resolve(&mut fonts, icons);
        assert_eq!(resolved.family, Some("my-icons"));
        assert_eq!(resolved.face, Some((700, Style::Normal)));
        assert!(system.add_named(&mut fonts, "x", b"no".to_vec()).is_err());
    }

    #[test]
    fn unknown_families_use_the_default_font() {
        let mut fonts = bundled_fonts();
        let resolved = system().resolve(&mut fonts, FontFamily::named("No Such Font"));
        assert_eq!(resolved.family, None);
    }

    #[test]
    fn han_shapes_follow_the_system_language() {
        assert_eq!(han_locale_of("ja-JP"), "ja");
        assert_eq!(han_locale_of("zh-Hant-TW"), "zh-TW");
        assert_eq!(han_locale_of("zh-Hant-HK"), "zh-HK");
        assert_eq!(han_locale_of("en-US"), "zh-CN");
        assert_eq!(han_locale_of(""), "zh-CN");
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn emoji_load_only_the_emoji_font() {
        let mut fonts = bundled_fonts();
        let mut system = SystemFonts::default();
        system.cover(&mut fonts, "👋🏽");
        assert!(system.installed.is_none());
        let emoji = fonts.db().faces().filter(|f| is_family(f, EMOJI_FAMILY));
        assert_eq!(emoji.count(), 1);
        // The app's fonts have a plain heart; the selector asks for red.
        let parts = system.emoji_parts(&mut fonts, "I ❤️ 1️⃣ ❤");
        assert_eq!(parts, std::slice::from_ref(&(2..8)));
        assert!(system.installed.is_none());
    }
}
