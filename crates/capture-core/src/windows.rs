use std::{collections::HashSet, env, process::Command};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OutputInfo {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f64,
    pub focused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    pub title: String,
    pub app_id: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub output_name: String,
    pub focused: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compositor {
    Hyprland,
    Sway,
    Niri,
    Unknown,
}

pub fn detect_compositor() -> Compositor {
    if env::var("HYPRLAND_INSTANCE_SIGNATURE")
        .map(|v| !v.is_empty())
        .unwrap_or(false)
    {
        return Compositor::Hyprland;
    }
    if env::var("NIRI_SOCKET")
        .map(|v| !v.is_empty())
        .unwrap_or(false)
    {
        return Compositor::Niri;
    }
    if env::var("SWAYSOCK")
        .map(|v| !v.is_empty())
        .unwrap_or(false)
    {
        return Compositor::Sway;
    }
    Compositor::Unknown
}

pub fn query_outputs_and_windows() -> (Vec<OutputInfo>, Vec<WindowInfo>) {
    match detect_compositor() {
        Compositor::Hyprland => query_hyprland(),
        Compositor::Sway => query_sway(),
        Compositor::Niri => query_niri(),
        Compositor::Unknown => (Vec::new(), Vec::new()),
    }
}

fn run_json_cmd(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

// ---------------------------------------------------------------------------
// Hyprland
// ---------------------------------------------------------------------------
fn query_hyprland() -> (Vec<OutputInfo>, Vec<WindowInfo>) {
    let monitors_json = run_json_cmd("hyprctl", &["-j", "monitors"]).unwrap_or_default();
    let clients_json = run_json_cmd("hyprctl", &["-j", "clients"]).unwrap_or_default();
    parse_hyprland(&monitors_json, &clients_json)
}

pub fn parse_hyprland(monitors_json: &str, clients_json: &str) -> (Vec<OutputInfo>, Vec<WindowInfo>) {
    let mut outputs = Vec::new();
    let mut active_ws_ids: HashSet<i64> = HashSet::new();
    let mut monitor_by_id: Vec<(i64, String)> = Vec::new();

    if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(monitors_json) {
        for m in arr {
            let name = m
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let id = m.get("id").and_then(|v| v.as_i64()).unwrap_or(-1);
            let scale = m.get("scale").and_then(|v| v.as_f64()).unwrap_or(1.0);
            let raw_w = m.get("width").and_then(|v| v.as_f64()).unwrap_or(1920.0);
            let raw_h = m.get("height").and_then(|v| v.as_f64()).unwrap_or(1080.0);
            let transform = m.get("transform").and_then(|v| v.as_i64()).unwrap_or(0);
            let (eff_w, eff_h) = if transform % 2 == 1 {
                (raw_h, raw_w)
            } else {
                (raw_w, raw_h)
            };
            let logical_w = (eff_w / scale.max(0.1)).round() as i32;
            let logical_h = (eff_h / scale.max(0.1)).round() as i32;
            let x = m.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let y = m.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let focused = m.get("focused").and_then(|v| v.as_bool()).unwrap_or(false);

            if let Some(ws_id) = m
                .get("activeWorkspace")
                .and_then(|w| w.get("id"))
                .and_then(|v| v.as_i64())
            {
                active_ws_ids.insert(ws_id);
            }
            monitor_by_id.push((id, name.clone()));
            outputs.push(OutputInfo {
                name,
                x,
                y,
                width: logical_w,
                height: logical_h,
                scale,
                focused,
            });
        }
    }

    let mut windows = Vec::new();
    if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(clients_json) {
        for c in arr {
            let mapped = c.get("mapped").and_then(|v| v.as_bool()).unwrap_or(true);
            let hidden = c.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false);
            if !mapped || hidden {
                continue;
            }
            let ws_id = c
                .get("workspace")
                .and_then(|w| w.get("id"))
                .and_then(|v| v.as_i64())
                .unwrap_or(-1);
            if !active_ws_ids.is_empty() && !active_ws_ids.contains(&ws_id) {
                continue;
            }
            let at = c.get("at").and_then(|v| v.as_array());
            let size = c.get("size").and_then(|v| v.as_array());
            let (Some(at), Some(size)) = (at, size) else {
                continue;
            };
            if at.len() < 2 || size.len() < 2 {
                continue;
            }
            let x = at[0].as_i64().unwrap_or(0) as i32;
            let y = at[1].as_i64().unwrap_or(0) as i32;
            let width = size[0].as_i64().unwrap_or(0) as i32;
            let height = size[1].as_i64().unwrap_or(0) as i32;
            if width <= 4 || height <= 4 {
                continue;
            }
            let mon_id = c.get("monitor").and_then(|v| v.as_i64()).unwrap_or(-1);
            let output_name = monitor_by_id
                .iter()
                .find(|(id, _)| *id == mon_id)
                .map(|(_, n)| n.clone())
                .unwrap_or_default();

            windows.push(WindowInfo {
                title: c
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                app_id: c
                    .get("class")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                x,
                y,
                width,
                height,
                output_name,
                focused: c.get("focusHistoryID").and_then(|v| v.as_i64()) == Some(0),
            });
        }
    }

    (outputs, windows)
}

// ---------------------------------------------------------------------------
// Sway
// ---------------------------------------------------------------------------
fn query_sway() -> (Vec<OutputInfo>, Vec<WindowInfo>) {
    let outputs_json = run_json_cmd("swaymsg", &["-t", "get_outputs"]).unwrap_or_default();
    let tree_json = run_json_cmd("swaymsg", &["-t", "get_tree"]).unwrap_or_default();
    parse_sway(&outputs_json, &tree_json)
}

pub fn parse_sway(outputs_json: &str, tree_json: &str) -> (Vec<OutputInfo>, Vec<WindowInfo>) {
    let mut outputs = Vec::new();
    if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(outputs_json) {
        for o in arr {
            if !o.get("active").and_then(|v| v.as_bool()).unwrap_or(false) {
                continue;
            }
            let rect = o.get("rect");
            let x = rect.and_then(|r| r.get("x")).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let y = rect.and_then(|r| r.get("y")).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let width = rect
                .and_then(|r| r.get("width"))
                .and_then(|v| v.as_i64())
                .unwrap_or(1920) as i32;
            let height = rect
                .and_then(|r| r.get("height"))
                .and_then(|v| v.as_i64())
                .unwrap_or(1080) as i32;
            outputs.push(OutputInfo {
                name: o
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                x,
                y,
                width,
                height,
                scale: o.get("scale").and_then(|v| v.as_f64()).unwrap_or(1.0),
                focused: o.get("focused").and_then(|v| v.as_bool()).unwrap_or(false),
            });
        }
    }

    let mut windows = Vec::new();
    if let Ok(tree) = serde_json::from_str::<serde_json::Value>(tree_json) {
        collect_sway_windows(&tree, "", &mut windows);
    }
    (outputs, windows)
}

fn collect_sway_windows(node: &serde_json::Value, current_output: &str, out: &mut Vec<WindowInfo>) {
    let node_type = node.get("type").and_then(|v| v.as_str()).unwrap_or_default();
    let output_name = if node_type == "output" {
        node.get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(current_output)
    } else {
        current_output
    };

    let visible = node.get("visible").and_then(|v| v.as_bool()).unwrap_or(false);
    let has_pid = node.get("pid").and_then(|v| v.as_i64()).is_some();
    if visible && has_pid && (node_type == "con" || node_type == "floating_con") {
        if let Some(rect) = node.get("rect") {
            let x = rect.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let y = rect.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let width = rect.get("width").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let height = rect.get("height").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            if width > 4 && height > 4 {
                out.push(WindowInfo {
                    title: node
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    app_id: node
                        .get("app_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    x,
                    y,
                    width,
                    height,
                    output_name: output_name.to_string(),
                    focused: node.get("focused").and_then(|v| v.as_bool()).unwrap_or(false),
                });
            }
        }
    }

    for key in ["nodes", "floating_nodes"] {
        if let Some(children) = node.get(key).and_then(|v| v.as_array()) {
            for child in children {
                collect_sway_windows(child, output_name, out);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Niri
// ---------------------------------------------------------------------------
fn query_niri() -> (Vec<OutputInfo>, Vec<WindowInfo>) {
    let outputs_json = run_json_cmd("niri", &["msg", "-j", "outputs"]).unwrap_or_default();
    let windows_json = run_json_cmd("niri", &["msg", "-j", "windows"]).unwrap_or_default();
    parse_niri(&outputs_json, &windows_json)
}

pub fn parse_niri(outputs_json: &str, windows_json: &str) -> (Vec<OutputInfo>, Vec<WindowInfo>) {
    let mut outputs = Vec::new();
    if let Ok(map) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(outputs_json)
    {
        for (name, val) in map {
            let Some(logical) = val.get("logical") else {
                continue;
            };
            outputs.push(OutputInfo {
                name,
                x: logical.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                y: logical.get("y").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                width: logical
                    .get("width")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(1920) as i32,
                height: logical
                    .get("height")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(1080) as i32,
                scale: logical.get("scale").and_then(|v| v.as_f64()).unwrap_or(1.0),
                focused: false,
            });
        }
    }

    let mut windows = Vec::new();
    if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(windows_json) {
        for w in arr {
            let layout = w.get("layout");
            let tile_size = layout
                .and_then(|l| l.get("tile_size"))
                .and_then(|v| v.as_array());
            let tile_pos = layout
                .and_then(|l| l.get("tile_pos_in_workspace_view"))
                .and_then(|v| v.as_array());
            let (Some(pos), Some(size)) = (tile_pos, tile_size) else {
                continue;
            };
            if pos.len() < 2 || size.len() < 2 {
                continue;
            }
            let x = pos[0].as_f64().unwrap_or(0.0).round() as i32;
            let y = pos[1].as_f64().unwrap_or(0.0).round() as i32;
            let width = size[0].as_f64().unwrap_or(0.0).round() as i32;
            let height = size[1].as_f64().unwrap_or(0.0).round() as i32;
            if width <= 4 || height <= 4 {
                continue;
            }
            windows.push(WindowInfo {
                title: w
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                app_id: w
                    .get("app_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                x,
                y,
                width,
                height,
                output_name: String::new(),
                focused: w.get("is_focused").and_then(|v| v.as_bool()).unwrap_or(false),
            });
        }
    }

    (outputs, windows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hyprland_monitors_and_clients() {
        let monitors = r#"[{"id":0,"name":"DP-1","width":2560,"height":1440,"x":0,"y":0,"scale":1.25,"transform":0,"focused":true,"activeWorkspace":{"id":2}}]"#;
        let clients = r#"[{"at":[100,80],"size":[900,600],"class":"foot","title":"Terminal","workspace":{"id":2},"monitor":0,"mapped":true,"hidden":false,"focusHistoryID":0},{"at":[0,0],"size":[400,400],"class":"bg","title":"Other","workspace":{"id":5},"monitor":0,"mapped":true,"hidden":false}]"#;

        let (outs, wins) = parse_hyprland(monitors, clients);
        assert_eq!(outs.len(), 1);
        assert_eq!(outs[0].name, "DP-1");
        assert_eq!(outs[0].width, 2048);
        assert_eq!(outs[0].height, 1152);
        assert_eq!(wins.len(), 1);
        assert_eq!(wins[0].app_id, "foot");
        assert_eq!(wins[0].output_name, "DP-1");
    }

    #[test]
    fn parses_niri_outputs_and_windows() {
        let outputs = r#"{"DP-1":{"logical":{"x":0,"y":0,"width":1920,"height":1080,"scale":1.0}}}"#;
        let windows = r#"[{"title":"Editor","app_id":"nvim","is_focused":true,"layout":{"tile_size":[1200.0,900.0],"tile_pos_in_workspace_view":[50.0,40.0]}}]"#;
        let (outs, wins) = parse_niri(outputs, windows);
        assert_eq!(outs.len(), 1);
        assert_eq!(outs[0].name, "DP-1");
        assert_eq!(wins.len(), 1);
        assert_eq!(wins[0].width, 1200);
        assert_eq!(wins[0].x, 50);
    }

    #[test]
    fn parses_sway_outputs_and_tree() {
        let outputs = r#"[{"name":"HDMI-A-1","active":true,"focused":true,"scale":1.0,"rect":{"x":0,"y":0,"width":1920,"height":1080}}]"#;
        let tree = r#"{"type":"root","nodes":[{"type":"output","name":"HDMI-A-1","nodes":[{"type":"con","pid":123,"visible":true,"focused":true,"name":"Browser","app_id":"firefox","rect":{"x":10,"y":20,"width":800,"height":600}}]}]}"#;
        let (outs, wins) = parse_sway(outputs, tree);
        assert_eq!(outs.len(), 1);
        assert_eq!(wins.len(), 1);
        assert_eq!(wins[0].app_id, "firefox");
        assert_eq!(wins[0].output_name, "HDMI-A-1");
    }
}
