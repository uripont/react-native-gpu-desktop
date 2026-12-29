//! Smaller copies of an image (mipmaps), so that one drawn well below its
//! own size does not lose lines between the pixels it samples.

use std::sync::LazyLock;

/// How many levels an image of this size has, itself included.
pub(super) fn level_count(width: u32, height: u32) -> u32 {
    width.max(height).max(1).ilog2() + 1
}

/// The image followed by each half-size level down to one pixel, tightly
/// packed, as `create_texture_with_data` reads them.
pub(super) fn chain(mut pixels: Vec<u8>, width: u32, height: u32) -> Vec<u8> {
    let (mut w, mut h) = (width as usize, height as usize);
    let mut start = 0;
    pixels.reserve_exact(pixels.len() / 3 + 4 * level_count(width, height) as usize);
    for _ in 1..level_count(width, height) {
        let level = halve(&pixels[start..], w, h);
        start = pixels.len();
        pixels.extend_from_slice(&level);
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
    }
    pixels
}

/// Averages 2x2 blocks in linear light. Colors weigh by their alpha: the
/// color of a transparent pixel is arbitrary and must not show at an edge.
pub(super) fn halve(pixels: &[u8], w: usize, h: usize) -> Vec<u8> {
    let (half_w, half_h) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = Vec::with_capacity(half_w * half_h * 4);
    let (linear, srgb) = (&*TO_LINEAR, &*TO_SRGB);
    for y in 0..half_h {
        let rows = [y * 2, (y * 2 + 1).min(h - 1)].map(|y| &pixels[y * w * 4..(y + 1) * w * 4]);
        for x in 0..half_w {
            let (mut color, mut alpha) = ([0.0f32; 3], 0.0f32);
            for row in rows {
                for x in [x * 2, (x * 2 + 1).min(w - 1)] {
                    let pixel = &row[x * 4..x * 4 + 4];
                    let a = f32::from(pixel[3]);
                    alpha += a;
                    for (sum, c) in color.iter_mut().zip(pixel) {
                        *sum += linear[usize::from(*c)] * a;
                    }
                }
            }
            let top = (srgb.len() - 1) as f32 / alpha.max(1.0);
            let [r, g, b] = color.map(|c| srgb[(c * top + 0.5) as usize]);
            out.extend_from_slice(&[r, g, b, (alpha / 4.0 + 0.5) as u8]);
        }
    }
    out
}

static TO_LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let c = i as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
});

/// Indexed by linear light times 4096.
static TO_SRGB: LazyLock<[u8; 4097]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let c = (i as f32 / 4096.0).min(1.0);
        let c = if c <= 0.003_130_8 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (c * 255.0 + 0.5) as u8
    })
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chain_ends_at_one_pixel() {
        assert_eq!(level_count(1, 1), 1);
        assert_eq!(level_count(5, 2), 3);
        // 5x2, 2x1, 1x1.
        assert_eq!(chain(vec![255; 5 * 2 * 4], 5, 2).len(), (10 + 2 + 1) * 4);
    }

    #[test]
    fn a_uniform_color_survives_every_level() {
        for color in [[0, 0, 0, 255], [255, 255, 255, 255], [40, 120, 200, 255]] {
            let levels = chain(color.repeat(16), 4, 4);
            assert!(levels.chunks_exact(4).all(|p| p == color), "{color:?}");
        }
    }

    #[test]
    fn black_and_white_average_in_linear_light() {
        let pixels = [[0, 0, 0, 255], [255, 255, 255, 255]].concat();
        assert_eq!(chain(pixels, 2, 1)[8..], [188, 188, 188, 255]);
    }

    #[test]
    fn a_transparent_pixel_does_not_tint_its_neighbor() {
        let pixels = [[255, 0, 0, 255], [0, 0, 0, 0]].concat();
        assert_eq!(chain(pixels, 2, 1)[8..], [255, 0, 0, 128]);
    }
}
