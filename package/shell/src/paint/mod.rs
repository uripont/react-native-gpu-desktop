//! Paint: the wgpu side of a frame. Draws the paint list `scene` produces
//! with wgpu: device choice (`gpu`), instanced rounded quads (`quads`),
//! images (`images`), glyphs (`glyphs`), what those three share (`frame`),
//! faded views drawn apart (`groups`), the order of it all in a frame
//! (`painter`), buffers that take only what changed (`upload`), PNG readback
//! (`capture`).
//! `color` is the RGBA type shared with `scene`.

pub(crate) mod capture;
pub(crate) mod color;
pub(crate) mod frame;
pub(crate) mod glyphs;
pub(crate) mod gpu;
pub(crate) mod groups;
pub(crate) mod images;
pub(crate) mod painter;
pub(crate) mod quads;
pub(crate) mod upload;
