//! Stand-in for `svg.rs` when the crate is built without the `svg` feature:
//! it has the same entry points, but recognises no SVG, so an SVG source is
//! an ordinary unsupported image.

use std::sync::Arc;

use cosmic_text::fontdb::Database;

/// No SVG exists without the feature.
pub enum Svg {}

pub fn parse(_markup: &[u8], _fonts: Arc<Database>) -> Result<Svg, String> {
    Err("svg images are not built in".into())
}

pub fn is_svg(_bytes: &[u8]) -> bool {
    false
}

pub fn size_of(_markup: &[u8]) -> Option<(u32, u32)> {
    None
}

impl Svg {
    pub fn size(&self) -> (f32, f32) {
        match *self {}
    }

    pub fn rasterize(&self, _width: u32, _height: u32) -> Result<Vec<u8>, String> {
        match *self {}
    }
}
