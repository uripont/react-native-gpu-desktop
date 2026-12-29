//! Font discovery and loading. Builds on cosmic-text's font database and
//! its `FontSystem`; adds the rule that an app's own fonts replace the
//! system font scan.

use cosmic_text::{fontdb::Database, FontSystem};

use super::system_fonts::ChosenFonts;
use crate::platform::default_font_files;

/// Fonts are app assets, not framework weight. When the app ships fonts
/// (Resources/fonts next to the executable, or RNGPU_FONTS), the font
/// system is built from ONLY those files, skipping the system font
/// library scan entirely (which costs ~250 ms and holds metadata for
/// every installed font). Try the platform's default files before scanning.
pub(crate) fn make_font_system() -> Result<FontSystem, String> {
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Some(dir) = std::env::var_os("RNGPU_FONTS") {
        dirs.push(dir.into());
    }
    if let Some(resources) = crate::assets::resources_dir() {
        dirs.push(resources.join("fonts"));
    }
    let defaults = default_font_files();
    if defaults.is_empty() {
        if let Some(exe_dir) = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        {
            // Repo-layout convenience for `cargo run`.
            dirs.push(exe_dir.join("../../assets/fonts"));
        }
    }
    let mut db = Database::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if matches!(ext, "ttf" | "otf" | "ttc") {
                // Mapped, so only what is read of a font takes memory.
                if let Err(e) = db.load_font_file(&path) {
                    log::warn!("cannot read font {}: {e}", path.display());
                }
            }
        }
        if !db.is_empty() {
            return Ok(with_default_family(db));
        }
    }
    for path in defaults {
        if let Err(e) = db.load_font_file(&path) {
            log::warn!("cannot read font {}: {e}", path.display());
            // The others alone cannot serve as the default.
            if db.is_empty() {
                break;
            }
        }
    }
    if !db.is_empty() {
        Ok(with_default_family(db))
    } else {
        log::warn!("no app fonts found; scanning system fonts");
        let fonts = FontSystem::new();
        if fonts.db().is_empty() {
            return Err("no fonts: put .ttf files in the app's Resources/fonts \
                        (or set RNGPU_FONTS), or install a system font"
                .into());
        }
        Ok(fonts)
    }
}

/// The bundled Inter faces only, for tests: no system font scan, and real
/// faces to shape with (an empty database panics inside cosmic-text).
#[cfg(test)]
pub(crate) fn bundled_fonts() -> FontSystem {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/fonts");
    let mut db = Database::new();
    db.load_fonts_dir(dir);
    assert!(!db.is_empty());
    with_default_family(db)
}

/// Resolve generic families to the first font we loaded.
fn with_default_family(mut db: Database) -> FontSystem {
    let first = db
        .faces()
        .find_map(|face| face.families.first())
        .map(|(name, _)| name.clone());
    if let Some(family) = first {
        db.set_sans_serif_family(family.clone());
        db.set_serif_family(family.clone());
        db.set_monospace_family(family);
    }
    FontSystem::new_with_locale_and_db_and_fallback("en-US".into(), db, ChosenFonts)
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn default_variable_font_shapes_and_paints_each_weight() {
    use cosmic_text::{Attrs, Buffer, Metrics, Shaping, SwashCache, Weight};
    let mut db = Database::new();
    db.load_font_file(&default_font_files()[0]).unwrap();
    let mut fonts = with_default_family(db);
    let mut swash = SwashCache::new();
    let mut buffer = Buffer::new(&mut fonts, Metrics::new(32.0, 40.0));
    let samples = [400, 500, 600, 700].map(|weight| {
        buffer.set_text(
            "Dashboard",
            &Attrs::new().weight(Weight(weight)),
            Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(&mut fonts, false);
        let line = buffer.layout_runs().next().unwrap();
        let key = line.glyphs[0].physical((0.0, 0.0), 2.0).cache_key;
        assert_eq!(key.font_weight, Weight(weight));
        let image = swash.get_image_uncached(&mut fonts, key).unwrap();
        let ink: u32 = image.data.iter().map(|&alpha| u32::from(alpha)).sum();
        (line.line_w, ink)
    });
    for pair in samples.windows(2) {
        assert_ne!(pair[0].0, pair[1].0, "{samples:?}");
        assert!(pair[0].1 < pair[1].1, "{samples:?}");
    }
}
