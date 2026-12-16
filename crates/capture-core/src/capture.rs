use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
};

use chrono::Local;
use serde::{Deserialize, Serialize};

use crate::error::{CaptureError, CaptureResult};

/// Uncompressed RGBA8 frame held in RAM (zero-copy shared with Qt6 via Arc<[u8]>).
#[derive(Debug, Clone)]
pub struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Captures an output (or full desktop if `output_name` is None) directly into RAM
/// using uncompressed PPM over stdout pipe (zero disk I/O, zero PNG overhead).
pub fn capture_screen_to_ram(output_name: Option<&str>) -> CaptureResult<CapturedFrame> {
    let mut cmd = Command::new("grim");
    cmd.arg("-t").arg("ppm");
    if let Some(name) = output_name {
        if !name.trim().is_empty() {
            cmd.arg("-o").arg(name);
        }
    }
    cmd.arg("-");

    let out = cmd
        .output()
        .map_err(|e| CaptureError::Backend(format!("failed to invoke grim: {e}")))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(CaptureError::Backend(format!(
            "grim exited with {}: {}",
            out.status,
            stderr.trim()
        )));
    }

    parse_ppm_to_rgba(&out.stdout)
}

/// Parses binary PPM (`P6`) bytes into an RGBA8 `CapturedFrame` in RAM.
pub fn parse_ppm_to_rgba(bytes: &[u8]) -> CaptureResult<CapturedFrame> {
    if bytes.len() < 11 || &bytes[0..2] != b"P6" {
        return Err(CaptureError::Backend(
            "invalid PPM stream (expected P6 header)".into(),
        ));
    }

    let mut pos = 2usize;
    let mut tokens: Vec<u32> = Vec::with_capacity(3);

    while tokens.len() < 3 && pos < bytes.len() {
        // Skip whitespace and comments
        while pos < bytes.len() {
            if bytes[pos] == b'#' {
                while pos < bytes.len() && bytes[pos] != b'\n' {
                    pos += 1;
                }
            } else if bytes[pos].is_ascii_whitespace() {
                pos += 1;
            } else {
                break;
            }
        }
        let start = pos;
        while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() && bytes[pos] != b'#' {
            pos += 1;
        }
        if start == pos {
            break;
        }
        let s = std::str::from_utf8(&bytes[start..pos])
            .map_err(|_| CaptureError::Backend("invalid UTF-8 in PPM header".into()))?;
        let val = s
            .parse::<u32>()
            .map_err(|_| CaptureError::Backend(format!("invalid PPM header value: {s}")))?;
        tokens.push(val);
    }

    if tokens.len() != 3 {
        return Err(CaptureError::Backend("incomplete PPM header".into()));
    }

    let width = tokens[0];
    let height = tokens[1];
    let maxval = tokens[2];
    if width == 0 || height == 0 || maxval != 255 {
        return Err(CaptureError::Backend(format!(
            "unsupported PPM dimensions/maxval: {width}x{height} maxval={maxval}"
        )));
    }

    // Single whitespace byte separates maxval from raw RGB payload
    if pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
        pos += 1;
    }

    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| CaptureError::Backend("PPM dimensions overflow".into()))?;
    let expected_rgb = pixel_count
        .checked_mul(3)
        .ok_or_else(|| CaptureError::Backend("PPM RGB byte length overflow".into()))?;

    let rgb = bytes.get(pos..pos + expected_rgb).ok_or_else(|| {
        CaptureError::Backend(format!(
            "truncated PPM payload: expected {expected_rgb} bytes, got {}",
            bytes.len().saturating_sub(pos)
        ))
    })?;

    let mut rgba = vec![255u8; pixel_count * 4];
    let (rgb_chunks, _) = rgb.as_chunks::<3>();
    let (rgba_chunks, _) = rgba.as_chunks_mut::<4>();
    for (src, dst) in rgb_chunks.iter().zip(rgba_chunks.iter_mut()) {
        dst[0] = src[0];
        dst[1] = src[1];
        dst[2] = src[2];
        dst[3] = 255;
    }

    Ok(CapturedFrame {
        width,
        height,
        rgba: Arc::from(rgba),
    })
}

/// Crops a `CapturedFrame` strictly in RAM in <2ms without touching disk.
pub fn crop_rgba(frame: &CapturedFrame, rect: PixelRect) -> CaptureResult<CapturedFrame> {
    if rect.width == 0 || rect.height == 0 {
        return Err(CaptureError::InvalidRegion(
            "width and height must be > 0".into(),
        ));
    }
    let x0 = rect.x.min(frame.width.saturating_sub(1));
    let y0 = rect.y.min(frame.height.saturating_sub(1));
    let w = rect.width.min(frame.width.saturating_sub(x0));
    let h = rect.height.min(frame.height.saturating_sub(y0));
    if w == 0 || h == 0 {
        return Err(CaptureError::InvalidRegion(
            "selection outside frame bounds".into(),
        ));
    }

    let src_stride = (frame.width as usize) * 4;
    let dst_stride = (w as usize) * 4;
    let mut out = vec![0u8; dst_stride * (h as usize)];

    for row in 0..(h as usize) {
        let src_start = ((y0 as usize) + row) * src_stride + (x0 as usize) * 4;
        let dst_start = row * dst_stride;
        out[dst_start..dst_start + dst_stride]
            .copy_from_slice(&frame.rgba[src_start..src_start + dst_stride]);
    }

    Ok(CapturedFrame {
        width: w,
        height: h,
        rgba: Arc::from(out),
    })
}

/// Encodes an RGBA8 frame to PNG bytes in memory.
pub fn encode_png_bytes(frame: &CapturedFrame) -> CaptureResult<Vec<u8>> {
    let mut buf = Vec::with_capacity((frame.width as usize) * (frame.height as usize));
    {
        let mut encoder = png::Encoder::new(&mut buf, frame.width, frame.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder
            .write_header()
            .map_err(|e| CaptureError::Png(e.to_string()))?;
        writer
            .write_image_data(&frame.rgba)
            .map_err(|e| CaptureError::Png(e.to_string()))?;
    }
    Ok(buf)
}

/// Saves a frame as PNG atomically (.tmp -> rename) in `dir`.
pub fn save_png_atomic(frame: &CapturedFrame, dir: &Path) -> CaptureResult<PathBuf> {
    fs::create_dir_all(dir)?;
    let ts = Local::now().format("%Y%m%d-%H%M%S");
    let target = dir.join(format!("eamm-shot-{ts}.png"));
    let tmp = dir.join(format!(".eamm-shot-{ts}.png.tmp"));

    let png_bytes = encode_png_bytes(frame)?;
    fs::write(&tmp, &png_bytes)?;
    fs::rename(&tmp, &target)?;
    Ok(target)
}

/// Copies an RGBA8 frame directly to the Wayland clipboard as PNG (`wl-copy`).
pub fn copy_frame_to_clipboard(frame: &CapturedFrame) -> CaptureResult<()> {
    let png_bytes = encode_png_bytes(frame)?;
    let mut child = Command::new("wl-copy")
        .args(["--type", "image/png"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| CaptureError::Backend(format!("failed to launch wl-copy: {e}")))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(&png_bytes)?;
    }

    let status = child.wait()?;
    if !status.success() {
        return Err(CaptureError::Backend(format!(
            "wl-copy exited with {status}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ppm_crops_and_encodes_png() {
        // 4x2 solid-colored P6 PPM
        let mut ppm = b"P6\n# test comment\n4 2\n255\n".to_vec();
        for y in 0..2u8 {
            for x in 0..4u8 {
                ppm.push(x * 60);
                ppm.push(y * 120);
                ppm.push(200);
            }
        }
        let frame = parse_ppm_to_rgba(&ppm).unwrap();
        assert_eq!(frame.width, 4);
        assert_eq!(frame.height, 2);
        assert_eq!(frame.rgba.len(), 4 * 2 * 4);
        assert_eq!(&frame.rgba[4..8], &[60, 0, 200, 255]);

        let cropped = crop_rgba(
            &frame,
            PixelRect {
                x: 1,
                y: 0,
                width: 2,
                height: 2,
            },
        )
        .unwrap();
        assert_eq!(cropped.width, 2);
        assert_eq!(cropped.height, 2);
        assert_eq!(&cropped.rgba[0..4], &[60, 0, 200, 255]);

        let png = encode_png_bytes(&cropped).unwrap();
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    }
}
