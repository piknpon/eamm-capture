use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use chrono::Local;

use crate::{
    capture::{encode_png_bytes, CapturedFrame},
    error::{CaptureError, CaptureResult},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Png,
    WebP,
    Heic,
}

impl ExportFormat {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "webp" => Self::WebP,
            "heic" | "heif" => Self::Heic,
            _ => Self::Png,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::WebP => "webp",
            Self::Heic => "heic",
        }
    }
}

/// Atomically exports `frame` in PNG (native Rust), WebP (`cwebp`/`ffmpeg`), or HEIC (`heif-enc`).
pub fn export_frame_atomic(
    frame: &CapturedFrame,
    dir: &Path,
    format: ExportFormat,
) -> CaptureResult<PathBuf> {
    fs::create_dir_all(dir)?;
    let ts = Local::now().format("%Y%m%d-%H%M%S");
    let target = dir.join(format!("eamm-shot-{ts}.{}", format.extension()));
    export_frame_to_path_atomic(frame, &target, format)
}

/// Atomically writes `frame` to an exact `target` path (`.tmp` -> rename in the same directory).
pub fn export_frame_to_path_atomic(
    frame: &CapturedFrame,
    target: &Path,
    format: ExportFormat,
) -> CaptureResult<PathBuf> {
    let dir = target.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let file_name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("eamm-shot.png");

    match format {
        ExportFormat::Png => {
            let tmp = dir.join(format!(".{file_name}.tmp"));
            let png_bytes = encode_png_bytes(frame)?;
            fs::write(&tmp, &png_bytes)?;
            fs::rename(&tmp, target)?;
            Ok(target.to_path_buf())
        }
        ExportFormat::WebP => export_via_temp_png_to_target(frame, target, |src, dst| {
            if let Ok(st) = Command::new("cwebp")
                .args(["-quiet", "-lossless"])
                .arg(src)
                .arg("-o")
                .arg(dst)
                .status()
            {
                if st.success() {
                    return Ok(());
                }
            }
            let st = Command::new("ffmpeg")
                .args(["-y", "-loglevel", "error", "-i"])
                .arg(src)
                .args(["-lossless", "1"])
                .arg(dst)
                .status()
                .map_err(|e| CaptureError::Backend(format!("cwebp/ffmpeg unavailable: {e}")))?;
            if !st.success() {
                return Err(CaptureError::Backend(format!(
                    "WebP encoder failed with {st}"
                )));
            }
            Ok(())
        }),
        ExportFormat::Heic => export_via_temp_png_to_target(frame, target, |src, dst| {
            let st = Command::new("heif-enc")
                .args(["-q", "92", "-o"])
                .arg(dst)
                .arg(src)
                .status()
                .map_err(|e| CaptureError::Backend(format!("heif-enc unavailable: {e}")))?;
            if !st.success() {
                return Err(CaptureError::Backend(format!("heif-enc failed with {st}")));
            }
            Ok(())
        }),
    }
}

fn export_via_temp_png_to_target<F>(
    frame: &CapturedFrame,
    target: &Path,
    encode_fn: F,
) -> CaptureResult<PathBuf>
where
    F: FnOnce(&Path, &Path) -> CaptureResult<()>,
{
    let dir = target.parent().unwrap_or_else(|| Path::new("."));
    let file_name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("eamm-shot");
    let src_tmp = dir.join(format!(".{file_name}.src.png.tmp"));
    let dst_tmp = dir.join(format!(".{file_name}.tmp"));

    let png_bytes = encode_png_bytes(frame)?;
    fs::write(&src_tmp, &png_bytes)?;

    let res = encode_fn(&src_tmp, &dst_tmp);
    let _ = fs::remove_file(&src_tmp);
    res?;

    fs::rename(&dst_tmp, target)?;
    Ok(target.to_path_buf())
}
