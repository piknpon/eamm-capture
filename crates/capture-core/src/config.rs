use std::{env, fs, path::PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptureConfig {
    pub screenshots_dir: String,
    pub recordings_dir: String,
    pub default_format: String,
    pub hdr_enabled: bool,
    pub ocr_languages: String,
    pub theme: ThemeConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeConfig {
    pub follow_eamm_shell: bool,
    pub fallback_palette: String,
    pub font_family: String,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        Self {
            screenshots_dir: format!("{home}/Pictures/Screenshots"),
            recordings_dir: format!("{home}/Videos/Recordings"),
            default_format: "png".to_string(),
            hdr_enabled: false,
            ocr_languages: "spa+eng".to_string(),
            theme: ThemeConfig::default(),
        }
    }
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            follow_eamm_shell: true,
            fallback_palette: "catppuccin".to_string(),
            font_family: "JetBrainsMono Nerd Font".to_string(),
        }
    }
}

impl CaptureConfig {
    pub fn load() -> Self {
        let mut cfg: Self = config_file_path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|raw| toml::from_str(&raw).ok())
            .unwrap_or_default();

        cfg.screenshots_dir = expand_tilde(&cfg.screenshots_dir);
        cfg.recordings_dir = expand_tilde(&cfg.recordings_dir);
        cfg
    }
}

pub fn expand_tilde(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/") {
        let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        return format!("{home}/{rest}");
    }
    path.to_string()
}

pub fn config_file_path() -> Option<PathBuf> {
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
        if !xdg.trim().is_empty() {
            return Some(PathBuf::from(xdg).join("eamm-capture/config.toml"));
        }
    }
    env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join(".config/eamm-capture/config.toml"))
}

pub fn colors_state_path() -> Option<PathBuf> {
    if let Ok(xdg) = env::var("XDG_STATE_HOME") {
        if !xdg.trim().is_empty() {
            return Some(PathBuf::from(xdg).join("eamm-shell/colors-state.json"));
        }
    }
    env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join(".local/state/eamm-shell/colors-state.json"))
}
