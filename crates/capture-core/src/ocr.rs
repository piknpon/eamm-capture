use std::{
    io::Write,
    process::{Command, Stdio},
};

use crate::{
    capture::{encode_png_bytes, CapturedFrame},
    error::{CaptureError, CaptureResult},
};

/// Runs Tesseract OCR directly on an in-RAM `CapturedFrame` (via stdin pipe, zero temp files),
/// copies the extracted text to the Wayland clipboard, and returns the recognized string.
pub fn run_ocr_on_frame(frame: &CapturedFrame, languages: &str) -> CaptureResult<String> {
    let png_bytes = encode_png_bytes(frame)?;
    let lang = if languages.trim().is_empty() {
        "eng"
    } else {
        languages.trim()
    };

    let mut child = Command::new("tesseract")
        .args(["stdin", "stdout", "-l", lang, "--psm", "6"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| CaptureError::Backend(format!("tesseract unavailable: {e}")))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(&png_bytes)?;
    }

    let output = child.wait_with_output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(CaptureError::Backend(format!(
            "tesseract failed ({}): {}",
            output.status,
            stderr.trim()
        )));
    }

    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !text.is_empty() {
        let _ = copy_text_to_clipboard(&text);
        notify_ocr(&text);
    }
    Ok(text)
}

pub fn copy_text_to_clipboard(text: &str) -> CaptureResult<()> {
    let mut child = Command::new("wl-copy")
        .args(["--type", "text/plain;charset=utf-8"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| CaptureError::Backend(format!("wl-copy unavailable: {e}")))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(text.as_bytes())?;
    }
    let _ = child.wait();
    Ok(())
}

fn notify_ocr(text: &str) {
    let preview: String = text.chars().take(120).collect();
    let _ = Command::new("notify-send")
        .args([
            "-a",
            "Eamm Capture",
            "-t",
            "3500",
            "OCR copiado al portapapeles",
            &preview,
        ])
        .spawn();
}
