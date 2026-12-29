//! The scene: the flattened, layout-free description of one frame (quads,
//! images, positioned text, hit rects) built from the retained Fabric
//! tree. This is the project's own code; the painter in `paint` only
//! draws what is described here.
//!
//! Submodules: `paint` (paint lists, geometry helpers),
//! `groups` (which faded views the painter draws apart), `flatten` (full
//! tree walk and the leaf-only patch that produce a paint list) and
//! `widgets` (host-drawn switch and spinner, scrollbars, caret and focus ring).

mod flatten;
mod gradient;
mod groups;
mod paint;
mod widgets;

#[cfg(test)]
mod flatten_tests;

pub use gradient::GpuGradientLayer;
pub use groups::quads_need_group;
pub use paint::{
    affine_about, affine_apply, affine_bounds, affine_invert, affine_mul, intersect_rect,
    rect_is_empty, Border, BorderStyle, Clip, ClipShape, HitRect, ImageSource, PaintGpuViewport,
    PaintImage, PaintList, PaintQuad, PaintText, PaintWebView, Shadow, IDENTITY,
};
