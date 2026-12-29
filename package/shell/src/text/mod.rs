//! Text: shaped-paragraph cache, measurement and font loading. Builds on
//! cosmic-text (shaping, layout); this module adds the cache keyed by
//! content and style, the measurement that answers Fabric's layout (with a
//! memo per width), views inside text, and the bundled font discovery.

mod block;
mod cache;
pub mod fonts;
mod runs;
mod shape;
mod style;
mod system_fonts;
#[cfg(test)]
mod tests;

pub use block::{measure_block, measure_lines, place_attachments, TextBlock, ATTACHMENT};
pub use cache::TextCache;
pub use runs::{FontFamily, TextRun, TextShadow};
pub use style::{EllipsisAt, Fit, Paragraph, TextAlign, TextStyle};
