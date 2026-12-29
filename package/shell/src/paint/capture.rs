//! Texture readback for the headless screenshot paths: copies a wgpu
//! texture to the CPU and writes it as a PNG (via the `png` crate).

use std::io::Write;

/// Bytes per row of a texture-to-buffer copy: wgpu wants rows padded to
/// a multiple of 256 bytes.
fn padded_bytes_per_row(width: u32) -> u32 {
    (width * 4).div_ceil(256) * 256
}

/// Padded BGRA rows -> tightly packed RGBA8, opaque. Padding bytes past
/// each row's `width * 4` are dropped. Short input yields fewer rows
/// rather than panicking; the PNG writer then reports the size mismatch.
fn bgra_rows_to_rgba(data: &[u8], width: u32, height: u32, bytes_per_row: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    if bytes_per_row == 0 {
        return pixels;
    }
    for row in data.chunks(bytes_per_row as usize).take(height as usize) {
        for px in row.chunks_exact(4).take(width as usize) {
            pixels.extend_from_slice(&[px[2], px[1], px[0], 255]);
        }
    }
    pixels
}

/// Read back a BGRA texture and write it as RGBA PNG. The caller decides
/// whether a failure is fatal.
pub(crate) fn save_png(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    w: u32,
    h: u32,
    out_path: &str,
) -> Result<(), String> {
    if w == 0 || h == 0 {
        return Err(format!("cannot save {out_path}: empty {w}x{h} frame"));
    }
    let bytes_per_row = padded_bytes_per_row(w);
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: u64::from(bytes_per_row) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder =
        device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));

    let slice = buf.slice(..);
    let (sender, mapped) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        // The receiver is alive until the poll below returns.
        let _ = sender.send(result);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| format!("cannot save {out_path}: device poll failed: {e:?}"))?;
    match mapped.try_recv() {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            return Err(format!(
                "cannot save {out_path}: readback map failed: {e:?}"
            ))
        }
        Err(e) => {
            return Err(format!(
                "cannot save {out_path}: readback never completed: {e}"
            ))
        }
    }
    let data = slice
        .get_mapped_range()
        .map_err(|e| format!("cannot save {out_path}: mapped range unavailable: {e}"))?;
    let pixels = bgra_rows_to_rgba(&data, w, h, bytes_per_row);
    drop(data);
    buf.unmap();

    let file =
        std::fs::File::create(out_path).map_err(|e| format!("cannot create {out_path}: {e}"))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .and_then(|mut writer| writer.write_image_data(&pixels))
        .map_err(|e| format!("cannot write {out_path}: {e}"))?;
    // Not `println!`, which panics once the reader of a pipe has gone.
    let _ = writeln!(std::io::stdout(), "wrote {out_path} ({w}x{h})");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_pad_to_256_bytes() {
        assert_eq!(padded_bytes_per_row(1), 256);
        assert_eq!(padded_bytes_per_row(64), 256);
        assert_eq!(padded_bytes_per_row(65), 512);
        assert_eq!(padded_bytes_per_row(1024), 4096);
    }

    #[test]
    fn bgra_becomes_opaque_rgba_without_row_padding() {
        // Two pixels per row, a 256-byte stride: the trailing bytes are
        // filler and must not reach the output.
        let stride = 256usize;
        let mut data = vec![0xEE; stride * 2];
        data[0..8].copy_from_slice(&[10, 20, 30, 0, 40, 50, 60, 0]);
        data[stride..stride + 8].copy_from_slice(&[1, 2, 3, 0, 4, 5, 6, 0]);
        let rgba = bgra_rows_to_rgba(&data, 2, 2, stride as u32);
        assert_eq!(
            rgba,
            vec![30, 20, 10, 255, 60, 50, 40, 255, 3, 2, 1, 255, 6, 5, 4, 255]
        );
    }

    #[test]
    fn short_readback_yields_fewer_rows_instead_of_panicking() {
        // Asked for 4 rows of 2 pixels, but only one row was read back.
        let data = vec![0u8; 256];
        let rgba = bgra_rows_to_rgba(&data, 2, 4, 256);
        assert_eq!(rgba.len(), 2 * 4, "one row of two pixels");
    }

    #[test]
    fn zero_stride_yields_no_pixels() {
        assert!(bgra_rows_to_rgba(&[1, 2, 3, 4], 1, 1, 0).is_empty());
    }
}
