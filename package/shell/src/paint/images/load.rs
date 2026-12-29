//! From an image file's bytes to pixels ready to upload: a still, an
//! animation of frames, or an SVG drawn at the size it is shown at.

use std::sync::Arc;

use cosmic_text::fontdb::Database;

use super::animation::{self, Animation};
use super::svg::{self, Svg};
use super::{decode, mips};

/// A decoded image file.
pub(super) enum Loaded {
    Still(Still),
    Animated(Animation),
}

/// One picture, with its mip levels.
pub(super) struct Still {
    /// Every mip level, largest first.
    pub rgba: Vec<u8>,
    pub size: (u32, u32),
    /// The size it is drawn at, in CSS px: its pixels, except for an SVG.
    pub natural: (f32, f32),
    /// The SVG it was drawn from, to draw again at another size.
    pub vector: Option<Arc<Svg>>,
}

impl Loaded {
    /// A still, from its RGBA pixels.
    pub fn still(rgba: Vec<u8>, width: u32, height: u32) -> Self {
        Self::Still(Still {
            rgba: mips::chain(rgba, width, height),
            size: (width, height),
            natural: (width as f32, height as f32),
            vector: None,
        })
    }
}

/// An image file, ready to upload. `scale` is the display's device pixels
/// per CSS px, which an SVG is drawn for.
pub(super) fn load(
    bytes: &[u8],
    max_dim: u32,
    scale: f32,
    fonts: &Arc<Database>,
) -> Result<Loaded, String> {
    if bytes.starts_with(b"GIF8") {
        return animation::decode(bytes, max_dim);
    }
    if svg::is_svg(bytes) {
        // At its own size; the store draws it again if it is shown at another.
        let svg = Arc::new(svg::parse(bytes, fonts.clone())?);
        let size = svg_pixels(svg.size(), scale, max_dim).ok_or("an svg with no size")?;
        return draw_svg(svg, size);
    }
    let (rgba, width, height) = decode::decode(bytes, max_dim)?;
    Ok(Loaded::still(rgba, width, height))
}

/// `svg` drawn into `size` pixels.
pub(super) fn draw_svg(svg: Arc<Svg>, size: (u32, u32)) -> Result<Loaded, String> {
    let rgba = svg.rasterize(size.0, size.1)?;
    Ok(Loaded::Still(Still {
        rgba: mips::chain(rgba, size.0, size.1),
        size,
        natural: svg.size(),
        vector: Some(svg),
    }))
}

/// The pixel size of an SVG drawn at `scale` device pixels per CSS px: its
/// aspect kept, its longer side within the texture limit.
pub(super) fn svg_pixels((w, h): (f32, f32), scale: f32, max_dim: u32) -> Option<(u32, u32)> {
    let (w, h) = (w * scale, h * scale);
    if !(w > 0.0 && h > 0.0 && w.max(h).is_finite()) {
        return None;
    }
    let fit = (max_dim as f32 / w.max(h)).min(1.0);
    Some((
        (w * fit).round().max(1.0) as u32,
        (h * fit).round().max(1.0) as u32,
    ))
}

/// Whether a texture of `have` pixels is too far from `want` to keep: it
/// would be blurred drawn larger, or wastefully big drawn smaller.
pub(super) fn off_size(have: (u32, u32), want: (u32, u32)) -> bool {
    let ratio = want.0.max(want.1) as f32 / have.0.max(have.1) as f32;
    !(0.5..=1.25).contains(&ratio)
}

/// The RGBA pixels of an image file, halved until neither side is past
/// `max`: for a picture drawn small, such as a window icon.
pub(crate) fn thumbnail(bytes: &[u8], max: u32) -> Result<(Vec<u8>, u32, u32), String> {
    // A cap the decoder checks, far past any icon.
    let (mut rgba, mut width, mut height) = decode::decode(bytes, 8192)?;
    while width.max(height) > max {
        rgba = mips::halve(&rgba, width as usize, height as usize);
        (width, height) = ((width / 2).max(1), (height / 2).max(1));
    }
    Ok((rgba, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_svg_is_sized_for_its_draw_scale_within_the_texture_limit() {
        assert_eq!(svg_pixels((24.0, 12.0), 2.0, 8192), Some((48, 24)));
        assert_eq!(svg_pixels((4.0, 2.0), 10_000.0, 8192), Some((8192, 4096)));
        assert_eq!(svg_pixels((0.0, 2.0), 1.0, 8192), None);
        assert_eq!(svg_pixels((2.0, 2.0), f32::INFINITY, 8192), None);
    }

    #[test]
    fn a_texture_is_kept_while_it_is_within_half_and_a_quarter_larger() {
        assert!(!off_size((100, 100), (110, 90)));
        assert!(off_size((100, 100), (130, 100)));
        assert!(off_size((100, 100), (40, 40)));
    }

    #[cfg(feature = "svg")]
    #[test]
    fn an_svg_loads_at_its_own_size_and_keeps_its_tree() {
        let markup = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="12"/>"#;
        let Ok(Loaded::Still(still)) = load(markup, 8192, 2.0, &Arc::new(Database::new())) else {
            panic!("not a still");
        };
        assert_eq!((still.natural, still.size), ((24.0, 12.0), (48, 24)));
        assert!(still.vector.is_some());
    }
}
