//! Image decoding of stills: PNG, JPEG and WebP, sniffed by magic number
//! (GIFs are in `animation`), plus the header-only size query Fabric's image
//! measure calls use. This module adds the checks (empty image, pixel count,
//! texture limit) that turn a bad file into an empty view.

use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use base64::Engine;

use super::resolve::load_bytes;
use super::svg;

/// The bytes of a data: URI, whose base64 may be wrapped or lack padding.
pub(super) fn base64_decode(data: &str) -> Result<Vec<u8>, base64::DecodeError> {
    const LENIENT: GeneralPurpose = GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    if data.contains(['\n', '\r']) {
        return LENIENT.decode(data.replace(['\n', '\r'], ""));
    }
    LENIENT.decode(data)
}

/// Accepts decoded RGBA only when the size is non-empty and the pixels
/// fill it exactly; anything else would be a bad texture upload.
pub(super) fn checked_rgba(rgba: Vec<u8>, w: u32, h: u32) -> Result<(Vec<u8>, u32, u32), String> {
    if w == 0 || h == 0 {
        return Err(format!("empty image {w}x{h}"));
    }
    let expected = w as usize * h as usize * 4;
    if rgba.len() != expected {
        return Err(format!(
            "decoded {} bytes, expected {expected} for {w}x{h}",
            rgba.len()
        ));
    }
    Ok((rgba, w, h))
}

/// The GPU refuses textures past its 2D limit; reject them from the header,
/// before any pixel is allocated, so the image falls back to an empty view.
pub(super) fn fits_texture(w: u32, h: u32, max_dim: u32) -> Result<(), String> {
    if w > max_dim || h > max_dim {
        return Err(format!("{w}x{h} exceeds the {max_dim}px texture limit"));
    }
    Ok(())
}

fn decode_png(bytes: &[u8], max_dim: u32) -> Result<(Vec<u8>, u32, u32), String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    fits_texture(reader.info().width, reader.info().height, max_dim)?;
    let mut buf = vec![0u8; reader.output_buffer_size().ok_or("png too large")?];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    buf.truncate(info.buffer_size());
    let (w, h) = (info.width, info.height);
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        // EXPAND|ALPHA leaves only the grayscale+alpha case to widen.
        png::ColorType::GrayscaleAlpha => buf
            .chunks_exact(2)
            .flat_map(|ga| [ga[0], ga[0], ga[0], ga[1]])
            .collect(),
        other => return Err(format!("unexpected png color type {other:?}")),
    };
    checked_rgba(rgba, w, h)
}

fn decode_jpeg(bytes: &[u8], max_dim: u32) -> Result<(Vec<u8>, u32, u32), String> {
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(bytes, options);
    decoder.decode_headers().map_err(|e| format!("{e:?}"))?;
    let (w, h) = decoder.dimensions().ok_or("no dimensions")?;
    let (w, h) = (w as u32, h as u32);
    fits_texture(w, h, max_dim)?;
    let pixels = decoder.decode().map_err(|e| format!("{e:?}"))?;
    let orientation = decoder.exif().map_or(1, |exif| orientation(exif));
    let (pixels, w, h) = checked_rgba(pixels, w, h)?;
    Ok(upright(pixels, w, h, orientation))
}

/// The orientation (1 to 8) an EXIF block gives, 1 if it gives none: a phone
/// stores a photo as the sensor saw it, and here how to turn it.
fn orientation(exif: &[u8]) -> u16 {
    fn read(exif: &[u8]) -> Option<u16> {
        let tiff = exif.strip_prefix(b"Exif\0\0").unwrap_or(exif);
        let little = tiff.starts_with(b"II");
        let short = |at: usize| {
            let bytes = tiff.get(at..at.checked_add(2)?)?.try_into().ok()?;
            Some(if little {
                u16::from_le_bytes(bytes)
            } else {
                u16::from_be_bytes(bytes)
            })
        };
        let bytes = tiff.get(4..8)?.try_into().ok()?;
        let directory = if little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        } as usize;
        // Entries of 12 bytes: the tag, its type, a count, the value.
        let entries = directory.checked_add(2)?;
        (0..short(directory)? as usize)
            .map(|index| entries.saturating_add(index * 12))
            .find(|&entry| short(entry) == Some(0x0112))
            .and_then(|entry| short(entry.checked_add(8)?))
    }
    read(exif).filter(|o| (1..=8).contains(o)).unwrap_or(1)
}

/// Orientations from 5 on lie on their side.
fn turned(w: u32, h: u32, orientation: u16) -> (u32, u32) {
    if orientation >= 5 {
        (h, w)
    } else {
        (w, h)
    }
}

/// The pixels turned and mirrored as `orientation` says.
fn upright(rgba: Vec<u8>, w: u32, h: u32, orientation: u16) -> (Vec<u8>, u32, u32) {
    if orientation <= 1 {
        return (rgba, w, h);
    }
    let (out_w, out_h) = turned(w, h, orientation);
    let mut out = Vec::with_capacity(rgba.len());
    for y in 0..out_h {
        for x in 0..out_w {
            let (from_x, from_y) = match orientation {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            let at = (from_y as usize * w as usize + from_x as usize) * 4;
            out.extend_from_slice(&rgba[at..at + 4]);
        }
    }
    (out, out_w, out_h)
}

fn decode_webp(bytes: &[u8], max_dim: u32) -> Result<(Vec<u8>, u32, u32), String> {
    let mut decoder =
        image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let (w, h) = decoder.dimensions();
    fits_texture(w, h, max_dim)?;
    let mut pixels = vec![0; decoder.output_buffer_size().ok_or("webp too large")?];
    decoder.read_image(&mut pixels).map_err(|e| e.to_string())?;
    if !decoder.has_alpha() {
        pixels = pixels
            .chunks_exact(3)
            .flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 255])
            .collect();
    }
    checked_rgba(pixels, w, h)
}

/// Bytes -> RGBA8 by magic-number sniffing (the URI's extension lies
/// often enough to not bother with it).
pub(super) fn decode(bytes: &[u8], max_dim: u32) -> Result<(Vec<u8>, u32, u32), String> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => decode_png(bytes, max_dim),
        [0xff, 0xd8, ..] => decode_jpeg(bytes, max_dim),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => {
            decode_webp(bytes, max_dim)
        }
        _ => Err("unsupported image format (png, jpeg, webp and gif are supported)".into()),
    }
}

/// Natural pixel size from the file header alone, no pixel decode.
/// Fabric's ImageManager answers `requestImage` with this so an
/// <Image> without explicit dimensions can be measured by Yoga, which
/// means it runs inside the layout pass: header-only keeps it cheap,
/// and the C++ side memoizes per URI so repeated measures cost nothing.
pub(crate) fn header_size(uri: &str) -> Option<(u32, u32)> {
    size_of(&load_bytes(uri).ok()?)
}

/// The pixel size an image file's header gives.
pub(crate) fn size_of(bytes: &[u8]) -> Option<(u32, u32)> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => {
            // read_info stops at the first IDAT: dimensions without
            // inflating a single scanline.
            let reader = png::Decoder::new(std::io::Cursor::new(bytes))
                .read_info()
                .ok()?;
            let info = reader.info();
            Some((info.width, info.height))
        }
        [0xff, 0xd8, ..] => {
            let mut decoder = zune_jpeg::JpegDecoder::new(bytes);
            decoder.decode_headers().ok()?;
            let (w, h) = decoder.dimensions()?;
            let orientation = decoder.exif().map_or(1, |exif| orientation(exif));
            Some(turned(w as u32, h as u32, orientation))
        }
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => {
            let decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).ok()?;
            Some(decoder.dimensions())
        }
        [b'G', b'I', b'F', b'8', ..] => {
            let decoder = gif::Decoder::new(bytes).ok()?;
            Some((decoder.width().into(), decoder.height().into()))
        }
        _ => svg::size_of(bytes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_bytes(w: u32, h: u32, color: png::ColorType, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(color);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().expect("png header");
        writer.write_image_data(data).expect("png data");
        drop(writer);
        out
    }

    fn data_uri(bytes: &[u8]) -> String {
        let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
        format!("data:image/png;base64,{encoded}")
    }

    #[test]
    fn base64_decodes_and_rejects_junk() {
        for text in ["aGVsbG8=", "aGVsbG8", "aGVs\r\nbG8="] {
            assert_eq!(base64_decode(text).as_deref(), Ok(&b"hello"[..]));
        }
        assert!(base64_decode("aGV!bG8=").is_err());
    }

    #[test]
    fn rgba_png_pixels_pass_through_unchanged() {
        let bytes = png_bytes(2, 1, png::ColorType::Rgba, &[1, 2, 3, 4, 5, 6, 7, 8]);
        let (rgba, w, h) = decode(&bytes, 8192).expect("valid png");
        assert_eq!((w, h), (2, 1));
        assert_eq!(rgba, vec![1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn grayscale_alpha_png_widens_to_rgba() {
        let bytes = png_bytes(1, 1, png::ColorType::GrayscaleAlpha, &[10, 200]);
        let (rgba, _, _) = decode(&bytes, 8192).expect("valid png");
        assert_eq!(rgba, vec![10, 10, 10, 200]);
    }

    #[test]
    fn header_size_reads_dimensions_without_decoding_pixels() {
        let bytes = png_bytes(3, 5, png::ColorType::Rgba, &[0; 3 * 5 * 4]);
        assert_eq!(header_size(&data_uri(&bytes)), Some((3, 5)));
    }

    #[test]
    fn an_image_past_the_texture_limit_is_refused() {
        let bytes = png_bytes(3, 1, png::ColorType::Rgba, &[0; 12]);
        assert!(decode(&bytes, 3).is_ok());
        assert!(decode(&bytes, 2).unwrap_err().contains("limit"));
    }

    #[test]
    fn unknown_format_has_no_size_and_does_not_decode() {
        let bmp = b"BM\x01\x00\x01\x00";
        assert_eq!(header_size(&data_uri(bmp)), None);
        assert!(decode(bmp, 8192).is_err());
    }

    #[test]
    fn webp_with_and_without_alpha_decodes_to_rgba() {
        for (color, pixel, expected) in [
            (image_webp::ColorType::Rgb8, &[1, 2, 3][..], [1, 2, 3, 255]),
            (
                image_webp::ColorType::Rgba8,
                &[1, 2, 3, 128],
                [1, 2, 3, 128],
            ),
        ] {
            let mut bytes = Vec::new();
            image_webp::WebPEncoder::new(&mut bytes)
                .encode(pixel, 1, 1, color)
                .expect("webp");
            assert_eq!(decode(&bytes, 8192), Ok((expected.to_vec(), 1, 1)));
            assert_eq!(size_of(&bytes), Some((1, 1)));
        }
    }

    #[test]
    fn a_gif_header_gives_its_size_without_decoding_a_frame() {
        let mut bytes = Vec::new();
        let mut encoder = gif::Encoder::new(&mut bytes, 2, 3, &[0, 0, 0]).expect("gif");
        encoder
            .write_frame(&gif::Frame {
                width: 2,
                height: 3,
                buffer: vec![0; 6].into(),
                ..Default::default()
            })
            .expect("gif frame");
        drop(encoder);
        assert_eq!(size_of(&bytes), Some((2, 3)));
    }

    #[test]
    fn truncated_png_is_an_error_not_a_panic() {
        let bytes = png_bytes(4, 4, png::ColorType::Rgba, &[0; 4 * 4 * 4]);
        assert!(decode(&bytes[..bytes.len() / 2], 8192).is_err());
    }

    #[test]
    fn jpeg_magic_over_garbage_is_an_error_not_a_panic() {
        let bytes = [0xff, 0xd8, 0xff, 0x00, 0x01, 0x02, 0x03];
        assert!(decode(&bytes, 8192).is_err());
        assert_eq!(header_size(&data_uri(&bytes)), None);
    }

    /// An EXIF block with an unrelated entry and then the orientation.
    fn exif(little: bool, orientation: u16) -> Vec<u8> {
        let short = |v: u16| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let long = |v: u32| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let mut out = b"Exif\0\0".to_vec();
        out.extend(if little { b"II" } else { b"MM" });
        out.extend(short(42));
        out.extend(long(8));
        out.extend(short(2));
        for (tag, value) in [(0x0100, 9), (0x0112, orientation)] {
            out.extend(short(tag));
            out.extend(short(3));
            out.extend(long(1));
            out.extend(short(value));
            out.extend(short(0));
        }
        out
    }

    #[test]
    fn the_orientation_is_read_from_exif() {
        assert_eq!(orientation(&exif(true, 6)), 6);
        assert_eq!(orientation(&exif(false, 8)), 8);
        assert_eq!(orientation(&exif(true, 9)), 1);
        let block = exif(true, 6);
        for end in 0..block.len() - 4 {
            assert_eq!(orientation(&block[..end]), 1, "cut at {end}");
        }
    }

    #[test]
    fn a_photo_is_turned_upright() {
        // Two rows of three: a b c / d e f.
        let pixels: Vec<u8> = b"abcdef".iter().flat_map(|&p| [p; 4]).collect();
        for (orientation, expected, size) in [
            (1, b"abcdef", (3, 2)),
            (2, b"cbafed", (3, 2)),
            (3, b"fedcba", (3, 2)),
            (4, b"defabc", (3, 2)),
            (5, b"adbecf", (2, 3)),
            (6, b"daebfc", (2, 3)),
            (7, b"fcebda", (2, 3)),
            (8, b"cfbead", (2, 3)),
        ] {
            let (out, w, h) = upright(pixels.clone(), 3, 2, orientation);
            let out: Vec<u8> = out.chunks_exact(4).map(|p| p[0]).collect();
            assert_eq!((&out[..], (w, h)), (&expected[..], size), "{orientation}");
        }
    }

    #[test]
    fn empty_or_mismatched_pixel_data_is_rejected() {
        assert!(checked_rgba(Vec::new(), 0, 0).is_err());
        assert!(checked_rgba(vec![0; 4], 0, 1).is_err());
        assert!(checked_rgba(vec![0; 3], 1, 1).is_err());
        assert!(checked_rgba(vec![0; 4], 1, 1).is_ok());
    }

    #[test]
    fn images_beyond_the_texture_limit_are_rejected() {
        assert!(fits_texture(8192, 8192, 8192).is_ok());
        assert!(fits_texture(8193, 4, 8192).is_err());
        assert!(fits_texture(4, 8193, 8192).is_err());
    }
}
