use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

use crate::{
    capture::CapturedFrame,
    error::{CaptureError, CaptureResult},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AnnotationCommand {
    Pen {
        points: Vec<[f32; 2]>,
        color: String,
        #[serde(default = "default_stroke")]
        stroke_width: f32,
    },
    Arrow {
        start: [f32; 2],
        end: [f32; 2],
        color: String,
        #[serde(default = "default_stroke")]
        stroke_width: f32,
    },
    Box {
        rect: [f32; 4], // [x, y, w, h] normalized 0..1
        color: String,
        #[serde(default = "default_stroke")]
        stroke_width: f32,
    },
    Highlight {
        rect: [f32; 4],
        color: String,
        #[serde(default = "default_highlight_opacity")]
        opacity: f32,
    },
    Redact {
        rect: [f32; 4],
        #[serde(default = "default_block_size")]
        block_size: u32,
    },
    Step {
        pos: [f32; 2],
        number: u32,
        color: String,
    },
    Text {
        pos: [f32; 2],
        text: String,
        color: String,
        #[serde(default = "default_text_size")]
        size: f32,
    },
}

fn default_stroke() -> f32 {
    3.0
}
fn default_highlight_opacity() -> f32 {
    0.34
}
fn default_block_size() -> u32 {
    14
}
fn default_text_size() -> f32 {
    20.0
}

#[derive(Debug, Default, Clone)]
pub struct AnnotationStack {
    items: Vec<AnnotationCommand>,
    redo: Vec<AnnotationCommand>,
}

impl AnnotationStack {
    pub fn push(&mut self, cmd: AnnotationCommand) {
        self.items.push(cmd);
        self.redo.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(cmd) = self.items.pop() {
            self.redo.push(cmd);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(cmd) = self.redo.pop() {
            self.items.push(cmd);
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.redo.clear();
    }

    pub fn items(&self) -> &[AnnotationCommand] {
        &self.items
    }

    pub fn can_undo(&self) -> bool {
        !self.items.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn next_step_number(&self) -> u32 {
        self.items
            .iter()
            .filter_map(|c| match c {
                AnnotationCommand::Step { number, .. } => Some(*number),
                _ => None,
            })
            .max()
            .unwrap_or(0)
            + 1
    }
}

pub fn parse_hex_color(hex: &str, alpha_override: Option<f32>) -> Color {
    let s = hex.trim().trim_start_matches('#');
    let (r, g, b, a) = if s.len() >= 6 {
        let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(137);
        let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(180);
        let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(250);
        let a = if s.len() == 8 {
            u8::from_str_radix(&s[6..8], 16).unwrap_or(255)
        } else {
            255
        };
        (r, g, b, a)
    } else {
        (137, 180, 250, 255)
    };
    let af = alpha_override.unwrap_or(a as f32 / 255.0).clamp(0.0, 1.0);
    Color::from_rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, af)
        .unwrap_or(Color::WHITE)
}

/// Renders all vector annotations + real pixelation redacts at exact 1:1 native resolution.
pub fn render_annotations(
    base: &CapturedFrame,
    commands: &[AnnotationCommand],
) -> CaptureResult<CapturedFrame> {
    if commands.is_empty() {
        return Ok(base.clone());
    }

    let w = base.width;
    let h = base.height;
    let mut rgba = base.rgba.to_vec();

    // 1) Apply real pixelation Redact blocks directly onto the RGBA buffer
    for cmd in commands {
        if let AnnotationCommand::Redact { rect, block_size } = cmd {
            apply_redact_mosaic(&mut rgba, w, h, *rect, (*block_size).max(4));
        }
    }

    // 2) Convert unpremultiplied RGBA -> tiny-skia premultiplied Pixmap
    let mut pixmap = Pixmap::new(w, h)
        .ok_or_else(|| CaptureError::Backend("failed to allocate tiny-skia pixmap".into()))?;
    copy_rgba_to_pixmap(&rgba, &mut pixmap);

    let wf = w as f32;
    let hf = h as f32;
    // Scale strokes proportionally to image height (baseline 720p)
    let scale_factor = (hf / 720.0).clamp(1.0, 4.0);

    for cmd in commands {
        match cmd {
            AnnotationCommand::Redact { .. } => {}
            AnnotationCommand::Pen {
                points,
                color,
                stroke_width,
            } => {
                if points.len() < 2 {
                    continue;
                }
                let mut pb = PathBuilder::new();
                pb.move_to(points[0][0] * wf, points[0][1] * hf);
                for pt in &points[1..] {
                    pb.line_to(pt[0] * wf, pt[1] * hf);
                }
                if let Some(path) = pb.finish() {
                    let mut paint = Paint::default();
                    paint.set_color(parse_hex_color(color, None));
                    paint.anti_alias = true;
                    let stroke = Stroke {
                        width: (stroke_width * scale_factor).max(1.5),
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                        ..Stroke::default()
                    };
                    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                }
            }
            AnnotationCommand::Arrow {
                start,
                end,
                color,
                stroke_width,
            } => {
                let x1 = start[0] * wf;
                let y1 = start[1] * hf;
                let x2 = end[0] * wf;
                let y2 = end[1] * hf;
                let dx = x2 - x1;
                let dy = y2 - y1;
                let len = (dx * dx + dy * dy).sqrt();
                if len < 2.0 {
                    continue;
                }
                let sw = (stroke_width * scale_factor).max(2.0);
                let head_len = (sw * 4.2).min(len * 0.5).max(10.0 * scale_factor);
                let angle = dy.atan2(dx);
                let spread = 0.45f32;

                let shaft_end_x = x2 - head_len * 0.65 * angle.cos();
                let shaft_end_y = y2 - head_len * 0.65 * angle.sin();

                let mut paint = Paint::default();
                paint.set_color(parse_hex_color(color, None));
                paint.anti_alias = true;

                let mut shaft = PathBuilder::new();
                shaft.move_to(x1, y1);
                shaft.line_to(shaft_end_x, shaft_end_y);
                if let Some(path) = shaft.finish() {
                    let stroke = Stroke {
                        width: sw,
                        line_cap: LineCap::Round,
                        ..Stroke::default()
                    };
                    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                }

                let mut head = PathBuilder::new();
                head.move_to(x2, y2);
                head.line_to(
                    x2 - head_len * (angle - spread).cos(),
                    y2 - head_len * (angle - spread).sin(),
                );
                head.line_to(
                    x2 - head_len * (angle + spread).cos(),
                    y2 - head_len * (angle + spread).sin(),
                );
                head.close();
                if let Some(path) = head.finish() {
                    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
                }
            }
            AnnotationCommand::Box {
                rect,
                color,
                stroke_width,
            } => {
                if let Some(r) = norm_rect_to_skia(*rect, wf, hf) {
                    let path = PathBuilder::from_rect(r);
                    let mut paint = Paint::default();
                    paint.set_color(parse_hex_color(color, None));
                    paint.anti_alias = true;
                    let stroke = Stroke {
                        width: (stroke_width * scale_factor).max(2.0),
                        line_join: LineJoin::Miter,
                        ..Stroke::default()
                    };
                    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                }
            }
            AnnotationCommand::Highlight {
                rect,
                color,
                opacity,
            } => {
                if let Some(r) = norm_rect_to_skia(*rect, wf, hf) {
                    let path = PathBuilder::from_rect(r);
                    let mut paint = Paint::default();
                    paint.set_color(parse_hex_color(color, Some(*opacity)));
                    paint.anti_alias = true;
                    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
                }
            }
            AnnotationCommand::Step { pos, number, color } => {
                let cx = pos[0] * wf;
                let cy = pos[1] * hf;
                let radius = 14.0 * scale_factor;
                if let Some(circle) = PathBuilder::from_circle(cx, cy, radius) {
                    let mut fill = Paint::default();
                    fill.set_color(parse_hex_color(color, None));
                    fill.anti_alias = true;
                    pixmap.fill_path(&circle, &fill, FillRule::Winding, Transform::identity(), None);

                    let mut ring = Paint::default();
                    ring.set_color(Color::from_rgba8(17, 17, 27, 230));
                    ring.anti_alias = true;
                    let stroke = Stroke {
                        width: 1.5 * scale_factor,
                        ..Stroke::default()
                    };
                    pixmap.stroke_path(&circle, &ring, &stroke, Transform::identity(), None);
                }

                let label = number.to_string();
                let px_size = 2.2 * scale_factor;
                let text_w = (label.len() as f32) * 6.0 * px_size - px_size;
                let text_h = 7.0 * px_size;
                draw_bitmap_text(
                    &mut pixmap,
                    &label,
                    cx - text_w * 0.5,
                    cy - text_h * 0.5,
                    px_size,
                    Color::from_rgba8(17, 17, 27, 255),
                );
            }
            AnnotationCommand::Text {
                pos,
                text,
                color,
                size,
            } => {
                if text.trim().is_empty() {
                    continue;
                }
                let x = pos[0] * wf;
                let y = pos[1] * hf;
                let px_size = ((*size / 7.0) * scale_factor).max(2.0);
                let text_w = (text.chars().count() as f32) * 6.0 * px_size;
                let text_h = 7.0 * px_size;
                let pad_x = 6.0 * scale_factor;
                let pad_y = 4.0 * scale_factor;

                // Subtle TUI badge behind text for readability on any wallpaper/code
                if let Some(bg_rect) =
                    Rect::from_xywh(x - pad_x, y - pad_y, text_w + pad_x * 2.0, text_h + pad_y * 2.0)
                {
                    let path = PathBuilder::from_rect(bg_rect);
                    let mut bg = Paint::default();
                    bg.set_color(Color::from_rgba8(24, 24, 37, 220));
                    pixmap.fill_path(&path, &bg, FillRule::Winding, Transform::identity(), None);

                    let mut border = Paint::default();
                    border.set_color(parse_hex_color(color, None));
                    let stroke = Stroke {
                        width: 1.2 * scale_factor,
                        ..Stroke::default()
                    };
                    pixmap.stroke_path(&path, &border, &stroke, Transform::identity(), None);
                }

                draw_bitmap_text(
                    &mut pixmap,
                    text,
                    x,
                    y,
                    px_size,
                    parse_hex_color(color, None),
                );
            }
        }
    }

    Ok(pixmap_to_captured_frame(&pixmap))
}

fn norm_rect_to_skia(rect: [f32; 4], wf: f32, hf: f32) -> Option<Rect> {
    let x = rect[0].min(rect[0] + rect[2]) * wf;
    let y = rect[1].min(rect[1] + rect[3]) * hf;
    let rw = rect[2].abs() * wf;
    let rh = rect[3].abs() * hf;
    if rw < 1.0 || rh < 1.0 {
        return None;
    }
    Rect::from_xywh(x, y, rw, rh)
}

fn apply_redact_mosaic(rgba: &mut [u8], w: u32, h: u32, rect: [f32; 4], block_size: u32) {
    let x0 = ((rect[0].clamp(0.0, 1.0)) * (w as f32)).floor() as u32;
    let y0 = ((rect[1].clamp(0.0, 1.0)) * (h as f32)).floor() as u32;
    let x1 = (((rect[0] + rect[2]).clamp(0.0, 1.0)) * (w as f32)).ceil() as u32;
    let y1 = (((rect[1] + rect[3]).clamp(0.0, 1.0)) * (h as f32)).ceil() as u32;
    let (min_x, max_x) = (x0.min(x1).min(w), x0.max(x1).min(w));
    let (min_y, max_y) = (y0.min(y1).min(h), y0.max(y1).min(h));
    if min_x >= max_x || min_y >= max_y {
        return;
    }

    let stride = (w as usize) * 4;
    let bs = block_size.max(4);

    let mut by = min_y;
    while by < max_y {
        let end_y = (by + bs).min(max_y);
        let mut bx = min_x;
        while bx < max_x {
            let end_x = (bx + bs).min(max_x);
            let mut sum_r: u64 = 0;
            let mut sum_g: u64 = 0;
            let mut sum_b: u64 = 0;
            let mut count: u64 = 0;

            for py in by..end_y {
                let row = (py as usize) * stride;
                for px in bx..end_x {
                    let idx = row + (px as usize) * 4;
                    sum_r += rgba[idx] as u64;
                    sum_g += rgba[idx + 1] as u64;
                    sum_b += rgba[idx + 2] as u64;
                    count += 1;
                }
            }
            if let (Some(avg_r), Some(avg_g), Some(avg_b)) = (
                sum_r.checked_div(count),
                sum_g.checked_div(count),
                sum_b.checked_div(count),
            ) {
                let (avg_r, avg_g, avg_b) = (avg_r as u8, avg_g as u8, avg_b as u8);
                for py in by..end_y {
                    let row = (py as usize) * stride;
                    for px in bx..end_x {
                        let idx = row + (px as usize) * 4;
                        rgba[idx] = avg_r;
                        rgba[idx + 1] = avg_g;
                        rgba[idx + 2] = avg_b;
                        rgba[idx + 3] = 255;
                    }
                }
            }
            bx = end_x;
        }
        by = end_y;
    }
}

pub(crate) fn copy_rgba_to_pixmap(rgba: &[u8], pixmap: &mut Pixmap) {
    let dst = pixmap.data_mut();
    let (src_px, _) = rgba.as_chunks::<4>();
    let (dst_px, _) = dst.as_chunks_mut::<4>();
    for (s, d) in src_px.iter().zip(dst_px.iter_mut()) {
        if s[3] == 255 {
            d[0] = s[0];
            d[1] = s[1];
            d[2] = s[2];
            d[3] = 255;
        } else {
            let a = s[3] as u16;
            d[0] = ((s[0] as u16 * a) / 255) as u8;
            d[1] = ((s[1] as u16 * a) / 255) as u8;
            d[2] = ((s[2] as u16 * a) / 255) as u8;
            d[3] = s[3];
        }
    }
}

pub(crate) fn pixmap_to_captured_frame(pixmap: &Pixmap) -> CapturedFrame {
    let src = pixmap.data();
    let mut out = vec![0u8; src.len()];
    let (src_px, _) = src.as_chunks::<4>();
    let (dst_px, _) = out.as_chunks_mut::<4>();
    for (s, d) in src_px.iter().zip(dst_px.iter_mut()) {
        let a = s[3];
        if a == 255 || a == 0 {
            d[0] = s[0];
            d[1] = s[1];
            d[2] = s[2];
            d[3] = a;
        } else {
            let af = a as u16;
            d[0] = ((s[0] as u16 * 255) / af).min(255) as u8;
            d[1] = ((s[1] as u16 * 255) / af).min(255) as u8;
            d[2] = ((s[2] as u16 * 255) / af).min(255) as u8;
            d[3] = a;
        }
    }
    CapturedFrame {
        width: pixmap.width(),
        height: pixmap.height(),
        rgba: Arc::from(out),
    }
}

/// Crisp 5x7 pixel-vector font for zero-dependency step numbers and annotations at any DPI.
fn draw_bitmap_text(pixmap: &mut Pixmap, text: &str, x: f32, y: f32, cell: f32, color: Color) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = false;

    for (ci, ch) in text.chars().enumerate() {
        let glyph = glyph_5x7(ch.to_ascii_uppercase());
        let gx = x + (ci as f32) * 6.0 * cell;
        for (row_idx, bits) in glyph.iter().enumerate() {
            for col_idx in 0..5 {
                if (bits >> (4 - col_idx)) & 1 == 1 {
                    if let Some(r) = Rect::from_xywh(
                        gx + (col_idx as f32) * cell,
                        y + (row_idx as f32) * cell,
                        cell,
                        cell,
                    ) {
                        pixmap.fill_rect(r, &paint, Transform::identity(), None);
                    }
                }
            }
        }
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        '?' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x00, 0x04],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        ' ' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        _ => [0x1F, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1F],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_annotations_and_undo_redo_at_native_resolution() {
        let base = CapturedFrame {
            width: 320,
            height: 200,
            rgba: Arc::from(vec![40u8; 320 * 200 * 4]),
        };
        let mut stack = AnnotationStack::default();
        stack.push(AnnotationCommand::Box {
            rect: [0.1, 0.1, 0.4, 0.4],
            color: "#89b4fa".into(),
            stroke_width: 3.0,
        });
        stack.push(AnnotationCommand::Step {
            pos: [0.5, 0.5],
            number: 1,
            color: "#f38ba8".into(),
        });
        stack.push(AnnotationCommand::Redact {
            rect: [0.6, 0.6, 0.2, 0.2],
            block_size: 8,
        });
        assert_eq!(stack.len(), 3);
        assert!(stack.undo());
        assert_eq!(stack.len(), 2);
        assert!(stack.redo());
        assert_eq!(stack.len(), 3);

        let rendered = render_annotations(&base, stack.items()).unwrap();
        assert_eq!(rendered.width, 320);
        assert_eq!(rendered.height, 200);
        assert_ne!(rendered.rgba.as_ref(), base.rgba.as_ref());
    }
}
