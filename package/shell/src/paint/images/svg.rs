//! SVG images: usvg parses the markup once, and resvg draws it at whatever
//! pixel size the image takes on screen. Text in an SVG is shaped with the
//! app's fonts, and no file or URL is ever read: an `<image>` inside one
//! can only hold a data: URI. react-native-svg's elements arrive here as
//! markup too (`fabric::svg`).

use std::sync::Arc;

use cosmic_text::fontdb::Database;
use resvg::{tiny_skia, usvg};

/// A parsed SVG document.
pub struct Svg {
    tree: usvg::Tree,
}

/// Parse SVG markup, shaping its text with `fonts`.
pub fn parse(markup: &[u8], fonts: Arc<Database>) -> Result<Svg, String> {
    let options = usvg::Options {
        fontdb: fonts,
        image_href_resolver: usvg::ImageHrefResolver {
            // Data URIs resolve; a path or a URL in an href does not.
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_data(markup, &options).map_err(|e| e.to_string())?;
    Ok(Svg { tree })
}

impl Svg {
    /// The intrinsic size in CSS px: from width and height, else the viewBox.
    pub fn size(&self) -> (f32, f32) {
        let size = self.tree.size();
        (size.width(), size.height())
    }

    /// The whole image drawn into a `width` x `height` pixel box, as RGBA8
    /// with straight alpha, the layout the image decoders return.
    pub fn rasterize(&self, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let mut pixmap = tiny_skia::Pixmap::new(width, height)
            .ok_or_else(|| format!("no {width}x{height} pixmap for an svg"))?;
        let (w, h) = self.size();
        let scale = tiny_skia::Transform::from_scale(width as f32 / w, height as f32 / h);
        resvg::render(&self.tree, scale, &mut pixmap.as_mut());
        // tiny-skia stores premultiplied alpha; the textures take straight.
        Ok(pixmap
            .pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect())
    }
}

/// Whether the bytes are SVG markup: they start with `<svg`, or with an XML
/// prolog, a comment or a doctype whose `<svg` comes in the first KB.
pub fn is_svg(bytes: &[u8]) -> bool {
    let body = bytes.trim_ascii_start();
    if body.starts_with(b"<svg") {
        return true;
    }
    let prolog = body.starts_with(b"<?xml")
        || body.starts_with(b"<!--")
        || body
            .get(..13)
            .is_some_and(|start| start.eq_ignore_ascii_case(b"<!DOCTYPE svg"));
    prolog
        && body[..body.len().min(1024)]
            .windows(4)
            .any(|w| w == b"<svg")
}

/// The rounded intrinsic size of SVG markup, for `getSize` and layout. No
/// fonts are needed: text does not change an image's size.
pub fn size_of(markup: &[u8]) -> Option<(u32, u32)> {
    if !is_svg(markup) {
        return None;
    }
    let svg = parse(markup, Arc::new(Database::new())).ok()?;
    let (w, h) = svg.size();
    Some((w.round() as u32, h.round() as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SVG: &str = r#"xmlns="http://www.w3.org/2000/svg""#;

    fn no_fonts() -> Arc<Database> {
        Arc::new(Database::new())
    }

    /// Whether the tree holds an `<image>`, at any depth.
    fn has_image(group: &usvg::Group) -> bool {
        group.children().iter().any(|node| match node {
            usvg::Node::Image(_) => true,
            usvg::Node::Group(inner) => has_image(inner),
            _ => false,
        })
    }

    #[test]
    fn size_comes_from_width_and_height_else_the_viewbox() {
        let sized = format!(r#"<svg {SVG} width="24" height="12" viewBox="0 0 48 48"/>"#);
        let svg = parse(sized.as_bytes(), no_fonts()).expect("svg");
        assert_eq!(svg.size(), (24.0, 12.0));
        let viewed = format!(r#"<svg {SVG} viewBox="0 0 30 15"/>"#);
        let svg = parse(viewed.as_bytes(), no_fonts()).expect("svg");
        assert_eq!(svg.size(), (30.0, 15.0));
    }

    #[test]
    fn a_full_rect_fills_every_pixel_at_any_size() {
        let markup = format!(
            r##"<svg {SVG} width="2" height="2"><rect width="2" height="2" fill="#f00"/></svg>"##
        );
        let svg = parse(markup.as_bytes(), no_fonts()).expect("svg");
        let rgba = svg.rasterize(8, 3).expect("pixels");
        assert_eq!(rgba.len(), 8 * 3 * 4);
        assert!(rgba.chunks_exact(4).all(|p| p == [255, 0, 0, 255]));
    }

    #[test]
    fn rasterized_pixels_have_straight_alpha() {
        // Half-transparent red: premultiplied output would be (128, 0, 0, 128).
        let markup = format!(
            r##"<svg {SVG} width="1" height="1"><rect width="1" height="1" fill="#f00" fill-opacity="0.5"/></svg>"##
        );
        let svg = parse(markup.as_bytes(), no_fonts()).expect("svg");
        let pixel = svg.rasterize(1, 1).expect("pixels");
        assert_eq!(pixel[..3], [255, 0, 0]);
        assert!((126..=129).contains(&pixel[3]), "alpha {}", pixel[3]);
    }

    #[test]
    fn files_and_urls_in_an_image_are_not_loaded() {
        let markup = format!(
            r#"<svg {SVG} xmlns:xlink="http://www.w3.org/1999/xlink" width="8" height="8">
                <image width="8" height="8" href="/etc/hosts"/>
                <image width="8" height="8" href="https://example.com/a.png"/>
            </svg>"#
        );
        let svg = parse(markup.as_bytes(), no_fonts()).expect("svg");
        assert!(!has_image(svg.tree.root()));
        // A data: URI is the one href that does resolve.
        let inline = format!(
            r#"<svg {SVG} xmlns:xlink="http://www.w3.org/1999/xlink" width="8" height="8">
                <image width="8" height="8" href="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg=="/>
            </svg>"#
        );
        let svg = parse(inline.as_bytes(), no_fonts()).expect("svg");
        assert!(has_image(svg.tree.root()));
    }

    #[test]
    fn text_is_drawn_only_with_fonts_to_shape_it() {
        let markup = format!(
            r#"<svg {SVG} width="120" height="40"><text x="4" y="32" font-size="32" font-family="Inter">Hi</text></svg>"#
        );
        let ink = |fonts: Arc<Database>| {
            let svg = parse(markup.as_bytes(), fonts).expect("svg");
            svg.rasterize(120, 40)
                .expect("pixels")
                .chunks_exact(4)
                .any(|p| p[3] > 0)
        };
        assert!(!ink(no_fonts()));
        let app = crate::text::fonts::bundled_fonts();
        assert!(ink(Arc::new(app.db().clone())));
    }

    #[test]
    fn svg_markup_is_recognised_by_its_content() {
        for markup in [
            &b"<svg/>"[..],
            &b"  \n\t<svg/>"[..],
            &b"<?xml version=\"1.0\"?>\n<!-- made with a tool -->\n<svg/>"[..],
            &b"<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\"><svg/>"[..],
        ] {
            assert!(is_svg(markup), "{}", String::from_utf8_lossy(markup));
        }
        for bytes in [
            &b"<html><svg/></html>"[..],
            &b"<?xml version=\"1.0\"?><root/>"[..],
            &b"\x89PNG\r\n\x1a\n<svg"[..],
            &b""[..],
        ] {
            assert!(!is_svg(bytes), "{}", String::from_utf8_lossy(bytes));
        }
        // An <svg> only counts within the first KB of the document.
        let late = [
            &b"<?xml version=\"1.0\"?>"[..],
            &[b' '; 2000][..],
            &b"<svg/>"[..],
        ]
        .concat();
        assert!(!is_svg(&late));
    }

    #[test]
    fn size_of_svg_is_its_rounded_intrinsic_size() {
        let markup = format!(r#"<svg {SVG} width="24.4" height="12"/>"#);
        assert_eq!(size_of(markup.as_bytes()), Some((24, 12)));
        assert_eq!(size_of(b"not svg"), None);
    }
}
