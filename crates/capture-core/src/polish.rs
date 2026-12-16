use serde::{Deserialize, Serialize};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Mask, Paint, PathBuilder, Pixmap, Point, Rect,
    SpreadMode, Transform,
};

use crate::{
    canvas::{copy_rgba_to_pixmap, parse_hex_color, pixmap_to_captured_frame},
    capture::CapturedFrame,
    error::{CaptureError, CaptureResult},
    theme::ThemePalette,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolishConfig {
    pub enabled: bool,
    pub preset: String, // "theme" | "catppuccin" | "sunset" | "ocean" | "emerald"
    pub padding: u32,
    pub corner_radius: u32,
    pub shadow: bool,
}

impl Default for PolishConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: "theme".into(),
            padding: 48,
            corner_radius: 12,
            shadow: true,
        }
    }
}

fn preset_colors(preset: &str, theme: &ThemePalette) -> (Color, Color) {
    match preset {
        "catppuccin" => (
            parse_hex_color("#89b4fa", None),
            parse_hex_color("#cba6f7", None),
        ),
        "sunset" => (
            parse_hex_color("#f38ba8", None),
            parse_hex_color("#fab387", None),
        ),
        "ocean" => (
            parse_hex_color("#74c7ec", None),
            parse_hex_color("#1e66f5", None),
        ),
        "emerald" => (
            parse_hex_color("#a6e3a1", None),
            parse_hex_color("#179299", None),
        ),
        _ => (
            parse_hex_color(&theme.accent, None),
            parse_hex_color(&theme.accent_alt, None),
        ),
    }
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<tiny_skia::Path> {
    let r = radius.min(w * 0.5).min(h * 0.5);
    if r <= 0.5 {
        return Rect::from_xywh(x, y, w, h).map(PathBuilder::from_rect);
    }
    let mut pb = PathBuilder::new();
    let k = r * 0.552_284_8; // cubic bezier circle approximation
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

/// Composites the screenshot at 1:1 native resolution onto a gradient backdrop with
/// optional soft shadow and anti-aliased rounded corners.
pub fn apply_polish(
    frame: &CapturedFrame,
    cfg: &PolishConfig,
    theme: &ThemePalette,
) -> CaptureResult<CapturedFrame> {
    if !cfg.enabled {
        return Ok(frame.clone());
    }

    let pad = cfg.padding.min(240);
    let out_w = frame.width.saturating_add(pad.saturating_mul(2));
    let out_h = frame.height.saturating_add(pad.saturating_mul(2));

    let mut canvas = Pixmap::new(out_w, out_h)
        .ok_or_else(|| CaptureError::Backend("failed to allocate polish pixmap".into()))?;

    // 1) Diagonal gradient backdrop
    let (c1, c2) = preset_colors(&cfg.preset, theme);
    if let Some(shader) = LinearGradient::new(
        Point::from_xy(0.0, 0.0),
        Point::from_xy(out_w as f32, out_h as f32),
        vec![GradientStop::new(0.0, c1), GradientStop::new(1.0, c2)],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Paint::default()
        };
        if let Some(full) = Rect::from_xywh(0.0, 0.0, out_w as f32, out_h as f32) {
            canvas.fill_rect(full, &paint, Transform::identity(), None);
        }
    }

    let fx = pad as f32;
    let fy = pad as f32;
    let fw = frame.width as f32;
    let fh = frame.height as f32;
    let radius = cfg.corner_radius as f32;

    // 2) Soft layered drop shadow
    if cfg.shadow {
        for layer in (1..=6).rev() {
            let spread = (layer as f32) * 3.5;
            let offset_y = (layer as f32) * 2.2;
            let alpha = (0.045 * (7 - layer) as f32).clamp(0.01, 0.25);
            if let Some(path) = rounded_rect_path(
                fx - spread * 0.4,
                fy + offset_y,
                fw + spread * 0.8,
                fh + spread * 0.5,
                radius + spread * 0.3,
            ) {
                let mut sp = Paint::default();
                sp.set_color(Color::from_rgba(0.0, 0.0, 0.0, alpha).unwrap_or(Color::BLACK));
                sp.anti_alias = true;
                canvas.fill_path(&path, &sp, FillRule::Winding, Transform::identity(), None);
            }
        }
    }

    // 3) Convert source frame into Pixmap and clip with anti-aliased rounded mask
    let mut src_pixmap = Pixmap::new(frame.width, frame.height)
        .ok_or_else(|| CaptureError::Backend("failed to allocate source pixmap".into()))?;
    copy_rgba_to_pixmap(&frame.rgba, &mut src_pixmap);

    let mut mask = Mask::new(out_w, out_h);
    if let (Some(ref mut m), Some(clip_path)) =
        (&mut mask, rounded_rect_path(fx, fy, fw, fh, radius))
    {
        m.fill_path(&clip_path, FillRule::Winding, true, Transform::identity());
    }

    canvas.draw_pixmap(
        pad as i32,
        pad as i32,
        src_pixmap.as_ref(),
        &tiny_skia::PixmapPaint::default(),
        Transform::identity(),
        mask.as_ref(),
    );

    Ok(pixmap_to_captured_frame(&canvas))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn polish_expands_canvas_by_exact_padding() {
        let frame = CapturedFrame {
            width: 200,
            height: 100,
            rgba: Arc::from(vec![180u8; 200 * 100 * 4]),
        };
        let cfg = PolishConfig {
            enabled: true,
            preset: "sunset".into(),
            padding: 32,
            corner_radius: 10,
            shadow: true,
        };
        let out = apply_polish(&frame, &cfg, &ThemePalette::default()).unwrap();
        assert_eq!(out.width, 264);
        assert_eq!(out.height, 164);
    }
}
