use std::{fs::File, io::BufReader, path::Path, process::Command, sync::Arc};

use crate::{
    capture::CapturedFrame,
    error::{CaptureError, CaptureResult},
};

/// Loads an image file from disk into an in-RAM 1:1 RGBA8 `CapturedFrame`.
/// Uses native Rust PNG decoding for PNGs and falls back to `ffmpeg` for JPEG/WebP/BMP/HEIC/AVIF.
pub fn load_image_file(path: &Path) -> CaptureResult<CapturedFrame> {
    if !path.exists() {
        return Err(CaptureError::Backend(format!(
            "image file not found: {}",
            path.display()
        )));
    }

    // Fast path: native Rust PNG decoder
    if let Ok(frame) = decode_png_native(path) {
        return Ok(frame);
    }

    // Universal fallback: decode any format (JPEG, WebP, HEIC, AVIF, BMP, TIFF) via ffmpeg -> PPM
    let out = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-f", "image2pipe", "-vcodec", "ppm", "-"])
        .output()
        .map_err(|e| CaptureError::Backend(format!("ffmpeg image decode unavailable: {e}")))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(CaptureError::Backend(format!(
            "failed to decode {}: {}",
            path.display(),
            stderr.trim()
        )));
    }

    crate::capture::parse_ppm_to_rgba(&out.stdout)
}

fn decode_png_native(path: &Path) -> CaptureResult<CapturedFrame> {
    let file = File::open(path)?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| CaptureError::Png(e.to_string()))?;

    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| CaptureError::Png(e.to_string()))?;
    let bytes = &buf[..info.buffer_size()];
    let pixel_count = (info.width as usize) * (info.height as usize);

    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => bytes.to_vec(),
        png::ColorType::Rgb => {
            let mut out = vec![255u8; pixel_count * 4];
            let (src_px, _) = bytes.as_chunks::<3>();
            let (dst_px, _) = out.as_chunks_mut::<4>();
            for (s, d) in src_px.iter().zip(dst_px.iter_mut()) {
                d[0] = s[0];
                d[1] = s[1];
                d[2] = s[2];
                d[3] = 255;
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = vec![255u8; pixel_count * 4];
            let (src_px, _) = bytes.as_chunks::<2>();
            let (dst_px, _) = out.as_chunks_mut::<4>();
            for (s, d) in src_px.iter().zip(dst_px.iter_mut()) {
                d[0] = s[0];
                d[1] = s[0];
                d[2] = s[0];
                d[3] = s[1];
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = vec![255u8; pixel_count * 4];
            let (dst_px, _) = out.as_chunks_mut::<4>();
            for (&g, d) in bytes.iter().zip(dst_px.iter_mut()) {
                d[0] = g;
                d[1] = g;
                d[2] = g;
                d[3] = 255;
            }
            out
        }
        _ => {
            return Err(CaptureError::Png(
                "unsupported PNG color type after transform".into(),
            ));
        }
    };

    Ok(CapturedFrame {
        width: info.width,
        height: info.height,
        rgba: Arc::from(rgba),
    })
}

/// Rotates an RGBA8 frame 90 degrees clockwise in RAM at 1:1 native resolution.
pub fn rotate_90_cw(frame: &CapturedFrame) -> CapturedFrame {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let src_idx = (y * w + x) * 4;
            let dst_x = h - 1 - y;
            let dst_y = x;
            let dst_idx = (dst_y * h + dst_x) * 4;
            out[dst_idx..dst_idx + 4].copy_from_slice(&frame.rgba[src_idx..src_idx + 4]);
        }
    }
    CapturedFrame {
        width: frame.height,
        height: frame.width,
        rgba: Arc::from(out),
    }
}

/// Flips an RGBA8 frame horizontally in RAM at 1:1 native resolution.
pub fn flip_horizontal(frame: &CapturedFrame) -> CapturedFrame {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let src_idx = (row + x) * 4;
            let dst_idx = (row + (w - 1 - x)) * 4;
            out[dst_idx..dst_idx + 4].copy_from_slice(&frame.rgba[src_idx..src_idx + 4]);
        }
    }
    CapturedFrame {
        width: frame.width,
        height: frame.height,
        rgba: Arc::from(out),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_frame_90_cw() {
        let f = CapturedFrame {
            width: 3,
            height: 2,
            rgba: Arc::from(vec![
                1, 0, 0, 255, 2, 0, 0, 255, 3, 0, 0, 255, // row 0
                4, 0, 0, 255, 5, 0, 0, 255, 6, 0, 0, 255, // row 1
            ]),
        };
        let r = rotate_90_cw(&f);
        assert_eq!(r.width, 2);
        assert_eq!(r.height, 3);
        // (0,0) of rotated should be (0,1) of original = 4
        assert_eq!(r.rgba[0], 4);
        // (1,0) of rotated should be (0,0) of original = 1
        assert_eq!(r.rgba[4], 1);
    }
}
