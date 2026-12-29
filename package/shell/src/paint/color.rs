//! The RGBA color shared by `scene` and `paint`.

/// An sRGB color with straight (not premultiplied) alpha, 0..=1 components.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color(pub [f32; 4]);

impl Color {
    pub const TRANSPARENT: Color = Color([0.0, 0.0, 0.0, 0.0]);

    /// The color with its alpha multiplied by `opacity`.
    pub fn faded(self, opacity: f32) -> Color {
        let [r, g, b, a] = self.0;
        Color([r, g, b, a * opacity])
    }

    /// The color as 0xAARRGGBB.
    pub fn to_argb(self) -> u32 {
        let [r, g, b, a] = self.0.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u32);
        a << 24 | r << 16 | g << 8 | b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argb_keeps_the_channel_order_and_the_opacity() {
        let c = Color([1.0, 0.5, 0.0, 1.0]);
        assert_eq!(c.to_argb(), 0xFFFF_8000);
        assert_eq!(c.faded(0.5).to_argb(), 0x80FF_8000);
    }
}
