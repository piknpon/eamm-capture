use std::fs;

use serde::{Deserialize, Serialize};

use crate::config::{colors_state_path, ThemeConfig};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemePalette {
    pub bg_base: String,
    pub bg_surface: String,
    pub bg_elevated: String,
    pub bg_overlay: String,
    pub border: String,
    pub border_strong: String,
    pub fg_primary: String,
    pub fg_secondary: String,
    pub fg_muted: String,
    pub fg_on_accent: String,
    pub accent: String,
    pub accent_alt: String,
    pub success: String,
    pub warning: String,
    pub danger: String,
    pub font_family: String,
    pub mode: String,
}

impl Default for ThemePalette {
    fn default() -> Self {
        Self::catppuccin_dark("JetBrainsMono Nerd Font")
    }
}

impl ThemePalette {
    pub fn catppuccin_dark(font_family: &str) -> Self {
        Self {
            bg_base: "#1a1b26".into(),
            bg_surface: "#24273a".into(),
            bg_elevated: "#313244".into(),
            bg_overlay: "#181825".into(),
            border: "#3b3e52".into(),
            border_strong: "#585b70".into(),
            fg_primary: "#cdd6f4".into(),
            fg_secondary: "#bac2de".into(),
            fg_muted: "#7f849c".into(),
            fg_on_accent: "#11111b".into(),
            accent: "#89b4fa".into(),
            accent_alt: "#cba6f7".into(),
            success: "#a6e3a1".into(),
            warning: "#f9e2af".into(),
            danger: "#f38ba8".into(),
            font_family: font_family.into(),
            mode: "dark".into(),
        }
    }

    pub fn load(cfg: &ThemeConfig) -> Self {
        let mut palette = Self::catppuccin_dark(&cfg.font_family);
        if !cfg.follow_eamm_shell {
            return palette;
        }
        let Some(path) = colors_state_path() else {
            return palette;
        };
        let Ok(raw) = fs::read_to_string(path) else {
            return palette;
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) else {
            return palette;
        };
        let colors = json
            .get("activePalette")
            .or_else(|| json.get("palette"))
            .or_else(|| json.get("colors"))
            .unwrap_or(&json);
        let pick = |keys: &[&str], fallback: &str| -> String {
            for k in keys {
                if let Some(s) = colors.get(*k).and_then(|v| v.as_str()) {
                    if s.starts_with('#') && (s.len() == 7 || s.len() == 9) {
                        return s.to_string();
                    }
                }
            }
            fallback.to_string()
        };

        palette.bg_base = pick(&["bg", "bgBase", "background", "surface"], &palette.bg_base);
        palette.bg_surface = pick(
            &["bgSurface", "bgCard", "surfaceContainer"],
            &palette.bg_surface,
        );
        palette.bg_elevated = pick(
            &["bgElevated", "surfaceContainerHigh"],
            &palette.bg_elevated,
        );
        palette.bg_overlay = pick(
            &["bgCard", "bg", "bgOverlay", "surfaceContainerLowest"],
            &palette.bg_overlay,
        );
        palette.border = pick(&["border", "outlineVariant"], &palette.border);
        palette.border_strong = pick(&["borderStrong", "outline"], &palette.border_strong);
        palette.fg_primary = pick(&["fg", "fgPrimary", "foreground", "onSurface"], &palette.fg_primary);
        palette.fg_secondary = pick(
            &["fgSubtle", "fgSecondary", "onSurfaceVariant"],
            &palette.fg_secondary,
        );
        palette.fg_muted = pick(&["fgMuted", "outline"], &palette.fg_muted);
        palette.fg_on_accent = pick(&["fgOnAccent", "onPrimary"], &palette.fg_on_accent);
        palette.accent = pick(&["accent", "primary"], &palette.accent);
        palette.accent_alt = pick(&["accentAlt", "secondary", "tertiary"], &palette.accent_alt);
        palette.success = pick(&["accentAlt", "success", "green"], &palette.success);
        palette.warning = pick(&["warning", "yellow"], &palette.warning);
        palette.danger = pick(&["urgent", "danger", "error", "red"], &palette.danger);

        if let Some(m) = colors
            .get("mode")
            .or_else(|| json.get("mode"))
            .and_then(|v| v.as_str())
        {
            palette.mode = m.to_string();
        }
        palette
    }
}
