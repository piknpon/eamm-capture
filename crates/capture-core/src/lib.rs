pub mod canvas;
pub mod capture;
pub mod config;
pub mod error;
pub mod export;
pub mod loader;
pub mod ocr;
pub mod polish;
pub mod recorder;
pub mod theme;
pub mod windows;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::RwLock,
};

use canvas::{render_annotations, AnnotationCommand, AnnotationStack};
use capture::{
    capture_screen_to_ram, copy_frame_to_clipboard, crop_rgba, save_png_atomic, CapturedFrame,
    PixelRect,
};
use config::CaptureConfig;
use error::{CaptureError, CaptureResult};
use export::{export_frame_atomic, export_frame_to_path_atomic, ExportFormat};
use polish::{apply_polish, PolishConfig};
use serde::Serialize;
use theme::ThemePalette;
use windows::{query_outputs_and_windows, OutputInfo, WindowInfo};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorStateSnapshot {
    pub base_width: u32,
    pub base_height: u32,
    pub output_width: u32,
    pub output_height: u32,
    pub annotation_count: usize,
    pub can_undo: bool,
    pub can_redo: bool,
    pub next_step: u32,
    pub has_source_file: bool,
    pub source_name: String,
    pub polish: PolishConfig,
}

pub struct CaptureEngine {
    pub config: CaptureConfig,
    theme: RwLock<ThemePalette>,
    outputs: RwLock<Vec<OutputInfo>>,
    windows: RwLock<Vec<WindowInfo>>,
    /// Per-output frozen RGBA8 frames held in RAM. Key `""` stores full desktop fallback.
    frozen_frames: RwLock<HashMap<String, CapturedFrame>>,
    /// Active 1:1 native-resolution editor session.
    editor_base: RwLock<Option<CapturedFrame>>,
    editor_base_history: RwLock<Vec<CapturedFrame>>,
    editor_source_path: RwLock<Option<PathBuf>>,
    editor_rendered: RwLock<Option<CapturedFrame>>,
    annotations: RwLock<AnnotationStack>,
    polish: RwLock<PolishConfig>,
}

impl CaptureEngine {
    pub fn new() -> CaptureResult<Self> {
        let config = CaptureConfig::load();
        let theme = ThemePalette::load(&config.theme);
        Ok(Self {
            config,
            theme: RwLock::new(theme),
            outputs: RwLock::new(Vec::new()),
            windows: RwLock::new(Vec::new()),
            frozen_frames: RwLock::new(HashMap::new()),
            editor_base: RwLock::new(None),
            editor_base_history: RwLock::new(Vec::new()),
            editor_source_path: RwLock::new(None),
            editor_rendered: RwLock::new(None),
            annotations: RwLock::new(AnnotationStack::default()),
            polish: RwLock::new(PolishConfig::default()),
        })
    }

    pub fn reload_theme(&self) -> ThemePalette {
        let palette = ThemePalette::load(&self.config.theme);
        if let Ok(mut guard) = self.theme.write() {
            *guard = palette.clone();
        }
        let _ = self.rerender_editor();
        palette
    }

    pub fn theme(&self) -> ThemePalette {
        self.theme.read().map(|g| g.clone()).unwrap_or_default()
    }

    /// Queries WM outputs & windows and captures each output directly into RAM.
    pub fn freeze_all_outputs(&self) -> CaptureResult<usize> {
        let (outputs, windows) = query_outputs_and_windows();
        let mut frames = HashMap::new();

        if outputs.is_empty() {
            let full = capture_screen_to_ram(None)?;
            frames.insert(String::new(), full);
        } else {
            for out in &outputs {
                match capture_screen_to_ram(Some(&out.name)) {
                    Ok(frame) => {
                        frames.insert(out.name.clone(), frame);
                    }
                    Err(err) => {
                        tracing::warn!("capture output {} failed: {}", out.name, err);
                    }
                }
            }
            if frames.is_empty() {
                let full = capture_screen_to_ram(None)?;
                frames.insert(String::new(), full);
            }
        }

        let count = frames.len();
        if let Ok(mut g) = self.outputs.write() {
            *g = outputs;
        }
        if let Ok(mut g) = self.windows.write() {
            *g = windows;
        }
        if let Ok(mut g) = self.frozen_frames.write() {
            *g = frames;
        }
        Ok(count)
    }

    pub fn outputs(&self) -> Vec<OutputInfo> {
        self.outputs.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn windows(&self) -> Vec<WindowInfo> {
        self.windows.read().map(|g| g.clone()).unwrap_or_default()
    }

    /// Returns a cloned Arc-backed `CapturedFrame` (O(1), zero pixel copy) for `output_name`.
    pub fn get_frozen_frame(&self, output_name: &str) -> Option<CapturedFrame> {
        let guard = self.frozen_frames.read().ok()?;
        guard
            .get(output_name)
            .or_else(|| guard.get(""))
            .or_else(|| guard.values().next())
            .cloned()
    }

    /// Crops a region (in physical pixel coordinates of `output_name`) in RAM.
    pub fn crop_output(&self, output_name: &str, rect: PixelRect) -> CaptureResult<CapturedFrame> {
        let frame = self
            .get_frozen_frame(output_name)
            .ok_or(CaptureError::NoFrame)?;
        crop_rgba(&frame, rect)
    }

    pub fn crop_and_copy(&self, output_name: &str, rect: PixelRect) -> CaptureResult<(u32, u32)> {
        let cropped = self.crop_output(output_name, rect)?;
        copy_frame_to_clipboard(&cropped)?;
        Ok((cropped.width, cropped.height))
    }

    pub fn crop_and_save(&self, output_name: &str, rect: PixelRect) -> CaptureResult<PathBuf> {
        let cropped = self.crop_output(output_name, rect)?;
        let dir = Path::new(&self.config.screenshots_dir);
        save_png_atomic(&cropped, dir)
    }

    /// Captures the focused output (or full desktop) directly and saves + copies to clipboard.
    pub fn capture_fullscreen_direct(&self) -> CaptureResult<PathBuf> {
        let (outputs, _) = query_outputs_and_windows();
        let focused = outputs
            .iter()
            .find(|o| o.focused)
            .map(|o| o.name.as_str());
        let frame = capture_screen_to_ram(focused)?;
        let _ = copy_frame_to_clipboard(&frame);
        let dir = Path::new(&self.config.screenshots_dir);
        save_png_atomic(&frame, dir)
    }

    // -----------------------------------------------------------------------
    // 1:1 Native Resolution Editor Pipeline
    // -----------------------------------------------------------------------
    pub fn open_editor_from_crop(&self, output_name: &str, rect: PixelRect) -> CaptureResult<()> {
        let cropped = self.crop_output(output_name, rect)?;
        if let Ok(mut g) = self.annotations.write() {
            g.clear();
        }
        if let Ok(mut g) = self.polish.write() {
            *g = PolishConfig::default();
        }
        if let Ok(mut g) = self.editor_base.write() {
            *g = Some(cropped.clone());
        }
        if let Ok(mut g) = self.editor_rendered.write() {
            *g = Some(cropped);
        }
        Ok(())
    }

    pub fn get_editor_frame(&self) -> Option<CapturedFrame> {
        self.editor_rendered.read().ok()?.clone()
    }

    fn rerender_editor(&self) -> CaptureResult<()> {
        let base = self
            .editor_base
            .read()
            .ok()
            .and_then(|g| g.clone())
            .ok_or(CaptureError::NoFrame)?;
        let cmds = self
            .annotations
            .read()
            .map(|g| g.items().to_vec())
            .unwrap_or_default();
        let polish_cfg = self.polish.read().map(|g| g.clone()).unwrap_or_default();
        let theme = self.theme();

        let annotated = render_annotations(&base, &cmds)?;
        let final_frame = apply_polish(&annotated, &polish_cfg, &theme)?;
        if let Ok(mut g) = self.editor_rendered.write() {
            *g = Some(final_frame);
        }
        Ok(())
    }

    pub fn editor_add_annotation(&self, cmd: AnnotationCommand) -> CaptureResult<()> {
        if let Ok(mut g) = self.annotations.write() {
            g.push(cmd);
        }
        self.rerender_editor()
    }

    pub fn editor_undo(&self) -> CaptureResult<bool> {
        let changed = self
            .annotations
            .write()
            .map(|mut g| g.undo())
            .unwrap_or(false);
        if changed {
            self.rerender_editor()?;
            return Ok(true);
        }
        // If no annotations to undo, undo last geometric transform (crop / rotate / flip)
        let prev_base = self.editor_base_history.write().ok().and_then(|mut g| g.pop());
        if let Some(prev) = prev_base {
            if let Ok(mut g) = self.editor_base.write() {
                *g = Some(prev);
            }
            self.rerender_editor()?;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn editor_redo(&self) -> CaptureResult<bool> {
        let changed = self
            .annotations
            .write()
            .map(|mut g| g.redo())
            .unwrap_or(false);
        if changed {
            self.rerender_editor()?;
        }
        Ok(changed)
    }

    pub fn editor_clear(&self) -> CaptureResult<()> {
        if let Ok(mut g) = self.annotations.write() {
            g.clear();
        }
        self.rerender_editor()
    }

    pub fn editor_set_polish(&self, cfg: PolishConfig) -> CaptureResult<()> {
        if let Ok(mut g) = self.polish.write() {
            *g = cfg;
        }
        self.rerender_editor()
    }

    pub fn editor_state(&self) -> EditorStateSnapshot {
        let base = self.editor_base.read().ok().and_then(|g| g.clone());
        let rendered = self.editor_rendered.read().ok().and_then(|g| g.clone());
        let (bw, bh) = base.as_ref().map(|f| (f.width, f.height)).unwrap_or((0, 0));
        let (ow, oh) = rendered
            .as_ref()
            .map(|f| (f.width, f.height))
            .unwrap_or((bw, bh));
        let (count, ann_undo, can_redo, next_step) = self
            .annotations
            .read()
            .map(|g| (g.len(), g.can_undo(), g.can_redo(), g.next_step_number()))
            .unwrap_or((0, false, false, 1));
        let has_base_hist = self
            .editor_base_history
            .read()
            .map(|g| !g.is_empty())
            .unwrap_or(false);
        let source_path = self.editor_source_path.read().ok().and_then(|g| g.clone());
        let has_source_file = source_path.is_some();
        let source_name = source_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let polish = self.polish.read().map(|g| g.clone()).unwrap_or_default();

        EditorStateSnapshot {
            base_width: bw,
            base_height: bh,
            output_width: ow,
            output_height: oh,
            annotation_count: count,
            can_undo: ann_undo || has_base_hist,
            can_redo,
            next_step,
            has_source_file,
            source_name,
            polish,
        }
    }

    pub fn editor_copy(&self) -> CaptureResult<(u32, u32)> {
        let frame = self.get_editor_frame().ok_or(CaptureError::NoFrame)?;
        copy_frame_to_clipboard(&frame)?;
        Ok((frame.width, frame.height))
    }

    pub fn editor_save(&self, format_str: &str) -> CaptureResult<PathBuf> {
        let frame = self.get_editor_frame().ok_or(CaptureError::NoFrame)?;
        let fmt = if format_str.trim().is_empty() {
            ExportFormat::parse(&self.config.default_format)
        } else {
            ExportFormat::parse(format_str)
        };
        let dir = Path::new(&self.config.screenshots_dir);
        export_frame_atomic(&frame, dir, fmt)
    }

    // -----------------------------------------------------------------------
    // Image File Editor (eamm-capture edit <file> / launch from eamm-vium-vium)
    // -----------------------------------------------------------------------
    pub fn open_editor_from_file(&self, path: &Path) -> CaptureResult<()> {
        let frame = loader::load_image_file(path)?;
        if let Ok(mut g) = self.annotations.write() {
            g.clear();
        }
        if let Ok(mut g) = self.editor_base_history.write() {
            g.clear();
        }
        if let Ok(mut g) = self.editor_source_path.write() {
            *g = Some(path.to_path_buf());
        }
        if let Ok(mut g) = self.polish.write() {
            *g = PolishConfig::default();
        }
        if let Ok(mut g) = self.editor_base.write() {
            *g = Some(frame.clone());
        }
        if let Ok(mut g) = self.editor_rendered.write() {
            *g = Some(frame);
        }
        Ok(())
    }

    fn push_base_history(&self, prev: CapturedFrame) {
        if let Ok(mut hist) = self.editor_base_history.write() {
            if hist.len() >= 10 {
                hist.remove(0);
            }
            hist.push(prev);
        }
    }

    pub fn editor_rotate_90(&self) -> CaptureResult<()> {
        let base = self
            .editor_base
            .read()
            .ok()
            .and_then(|g| g.clone())
            .ok_or(CaptureError::NoFrame)?;
        self.push_base_history(base.clone());
        let rotated = loader::rotate_90_cw(&base);
        if let Ok(mut g) = self.editor_base.write() {
            *g = Some(rotated);
        }
        self.rerender_editor()
    }

    pub fn editor_flip_h(&self) -> CaptureResult<()> {
        let base = self
            .editor_base
            .read()
            .ok()
            .and_then(|g| g.clone())
            .ok_or(CaptureError::NoFrame)?;
        self.push_base_history(base.clone());
        let flipped = loader::flip_horizontal(&base);
        if let Ok(mut g) = self.editor_base.write() {
            *g = Some(flipped);
        }
        self.rerender_editor()
    }

    /// Crops the active editor image at 1:1 native resolution using normalized [0..1] coords.
    pub fn editor_crop_norm(&self, nx: f32, ny: f32, nw: f32, nh: f32) -> CaptureResult<()> {
        let base = self
            .editor_base
            .read()
            .ok()
            .and_then(|g| g.clone())
            .ok_or(CaptureError::NoFrame)?;
        let x = (nx.clamp(0.0, 1.0) * (base.width as f32)).round() as u32;
        let y = (ny.clamp(0.0, 1.0) * (base.height as f32)).round() as u32;
        let w = (nw.clamp(0.0, 1.0) * (base.width as f32)).round() as u32;
        let h = (nh.clamp(0.0, 1.0) * (base.height as f32)).round() as u32;
        let cropped = crop_rgba(&base, PixelRect { x, y, width: w, height: h })?;
        self.push_base_history(base);
        if let Ok(mut g) = self.annotations.write() {
            g.clear();
        }
        if let Ok(mut g) = self.editor_base.write() {
            *g = Some(cropped);
        }
        self.rerender_editor()
    }

    /// Atomically overwrites the opened source file (preserving its format if PNG/WebP/HEIC, else PNG).
    pub fn editor_save_overwrite(&self) -> CaptureResult<PathBuf> {
        let target = self
            .editor_source_path
            .read()
            .ok()
            .and_then(|g| g.clone())
            .ok_or_else(|| CaptureError::Backend("no source file opened".into()))?;
        let frame = self.get_editor_frame().ok_or(CaptureError::NoFrame)?;
        let ext = target
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("png");
        let fmt = ExportFormat::parse(ext);
        export_frame_to_path_atomic(&frame, &target, fmt)
    }

    // -----------------------------------------------------------------------
    // OCR & Screen Recording
    // -----------------------------------------------------------------------
    pub fn crop_and_ocr(&self, output_name: &str, rect: PixelRect) -> CaptureResult<String> {
        let cropped = self.crop_output(output_name, rect)?;
        ocr::run_ocr_on_frame(&cropped, &self.config.ocr_languages)
    }

    pub fn editor_run_ocr(&self) -> CaptureResult<String> {
        let frame = self.get_editor_frame().ok_or(CaptureError::NoFrame)?;
        ocr::run_ocr_on_frame(&frame, &self.config.ocr_languages)
    }

    pub fn start_recording(&self, req: &recorder::RecordRequest) -> CaptureResult<()> {
        recorder::spawn_recording_worker(req)
    }

    pub fn run_record_worker_json(&self, json: &str) -> CaptureResult<PathBuf> {
        let req: recorder::RecordRequest = serde_json::from_str(json)?;
        let dir = Path::new(&self.config.recordings_dir);
        recorder::run_recording_worker(&req, dir)
    }

    pub fn stop_recording(&self) -> CaptureResult<bool> {
        recorder::stop_active_recording()
    }
}
