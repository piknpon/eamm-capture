use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use chrono::Local;
use serde::{Deserialize, Serialize};

use crate::error::{CaptureError, CaptureResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordingState {
    pub state: String, // "idle" | "recording" | "encoding"
    #[serde(default)]
    pub pid: u32,
    #[serde(default)]
    pub wf_pid: u32,
    pub format: String,
    pub elapsed_sec: u64,
    pub limit_sec: u64,
    pub output_path: String,
}

impl Default for RecordingState {
    fn default() -> Self {
        Self {
            state: "idle".into(),
            pid: 0,
            wf_pid: 0,
            format: "mp4".into(),
            elapsed_sec: 0,
            limit_sec: 0,
            output_path: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordRequest {
    pub output_name: String,
    /// Optional geometry in global logical coordinates: "x,y WxH"
    pub geometry: String,
    pub format: String, // "mp4" | "gif" | "apng" | "webp"
    pub duration_sec: u64,
    pub audio: bool,
    pub hdr: bool,
}

pub fn runtime_dir() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_RUNTIME_DIR") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("eamm-capture");
        }
    }
    PathBuf::from("/tmp/eamm-capture")
}

pub fn state_file_path() -> PathBuf {
    runtime_dir().join("state.json")
}

pub fn write_state_atomic(state: &RecordingState) -> CaptureResult<()> {
    let dir = runtime_dir();
    fs::create_dir_all(&dir)?;
    let target = state_file_path();
    let tmp = dir.join(".state.json.tmp");
    let data = serde_json::to_vec_pretty(state)?;
    fs::write(&tmp, &data)?;
    fs::rename(&tmp, &target)?;
    Ok(())
}

pub fn read_state() -> RecordingState {
    fs::read_to_string(state_file_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

/// Spawns a detached background worker (`eamm-capture _record-worker ...`) so the UI exits cleanly.
pub fn spawn_recording_worker(req: &RecordRequest) -> CaptureResult<()> {
    let exe = env::current_exe()
        .map_err(|e| CaptureError::Backend(format!("cannot locate eamm-capture binary: {e}")))?;
    let payload = serde_json::to_string(req)?;
    Command::new(exe)
        .args(["_record-worker", &payload])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| CaptureError::Backend(format!("failed to spawn record worker: {e}")))?;
    Ok(())
}

/// Stops an active recording cleanly by sending SIGINT to `wf-recorder` (flushing container headers).
pub fn stop_active_recording() -> CaptureResult<bool> {
    let st = read_state();
    if st.state != "recording" || (st.wf_pid == 0 && st.pid == 0) {
        return Ok(false);
    }
    let target_pid = if st.wf_pid > 0 { st.wf_pid } else { st.pid };
    let status = Command::new("kill")
        .args(["-INT", &target_pid.to_string()])
        .status()
        .map_err(|e| CaptureError::Backend(format!("failed to signal recorder: {e}")))?;
    Ok(status.success())
}

struct TempFileGuard(Option<PathBuf>);
impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = fs::remove_file(path);
        }
    }
}

/// Runs inside the detached `_record-worker` process: supervises `wf-recorder`, updates
/// `$XDG_RUNTIME_DIR/eamm-capture/state.json` every second, transcodes if needed, and cleans up.
pub fn run_recording_worker(req: &RecordRequest, recordings_dir: &Path) -> CaptureResult<PathBuf> {
    fs::create_dir_all(recordings_dir)?;
    let ts = Local::now().format("%Y%m%d-%H%M%S");
    let fmt = match req.format.trim().to_ascii_lowercase().as_str() {
        "gif" => "gif",
        "apng" => "apng",
        "webp" => "webp",
        _ => "mp4",
    };

    let final_ext = if fmt == "apng" { "png" } else { fmt };
    let final_path = recordings_dir.join(format!("eamm-rec-{ts}.{final_ext}"));
    let needs_transcode = fmt != "mp4" || req.hdr;
    let raw_mp4 = if needs_transcode {
        runtime_dir().join(format!(".eamm-raw-{ts}.mp4"))
    } else {
        final_path.clone()
    };
    let _temp_guard = TempFileGuard(if needs_transcode {
        Some(raw_mp4.clone())
    } else {
        None
    });

    fs::create_dir_all(runtime_dir())?;

    let mut cmd = Command::new("wf-recorder");
    if !req.geometry.trim().is_empty() {
        cmd.args(["-g", req.geometry.trim()]);
    } else if !req.output_name.trim().is_empty() {
        cmd.args(["-o", req.output_name.trim()]);
    }
    if req.audio {
        cmd.arg("--audio");
    }
    cmd.arg("-f").arg(&raw_mp4);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let mut child = cmd
        .spawn()
        .map_err(|e| CaptureError::Backend(format!("wf-recorder unavailable: {e}")))?;

    let wf_pid = child.id();
    let self_pid = std::process::id();
    let start = Instant::now();

    let mut state = RecordingState {
        state: "recording".into(),
        pid: self_pid,
        wf_pid,
        format: fmt.into(),
        elapsed_sec: 0,
        limit_sec: req.duration_sec,
        output_path: final_path.to_string_lossy().to_string(),
    };
    let _ = write_state_atomic(&state);

    loop {
        match child.try_wait()? {
            Some(_) => break,
            None => {
                let elapsed = start.elapsed().as_secs();
                if elapsed != state.elapsed_sec {
                    state.elapsed_sec = elapsed;
                    let _ = write_state_atomic(&state);
                }
                if req.duration_sec > 0 && elapsed >= req.duration_sec {
                    let _ = Command::new("kill")
                        .args(["-INT", &wf_pid.to_string()])
                        .status();
                    let _ = child.wait();
                    break;
                }
                thread::sleep(Duration::from_millis(250));
            }
        }
    }

    if needs_transcode && raw_mp4.exists() {
        state.state = "encoding".into();
        let _ = write_state_atomic(&state);
        transcode_recording(&raw_mp4, &final_path, fmt, req.hdr)?;
    }

    let _ = write_state_atomic(&RecordingState::default());

    let _ = Command::new("notify-send")
        .args([
            "-a",
            "Eamm Capture",
            "-t",
            "4000",
            "Grabación guardada",
            &final_path.to_string_lossy(),
        ])
        .spawn();

    Ok(final_path)
}

fn transcode_recording(src: &Path, dst: &Path, fmt: &str, hdr: bool) -> CaptureResult<()> {
    let tonemap = "zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv,format=yuv420p";
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-y", "-loglevel", "error", "-i"]).arg(src);

    match fmt {
        "gif" => {
            let vf = if hdr {
                format!("{tonemap},fps=15,scale=iw:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse")
            } else {
                "fps=15,scale=iw:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse"
                    .to_string()
            };
            cmd.args(["-vf", &vf, "-loop", "0"]).arg(dst);
        }
        "apng" => {
            let vf = if hdr {
                format!("{tonemap},fps=15")
            } else {
                "fps=15".to_string()
            };
            cmd.args(["-vf", &vf, "-plays", "0", "-f", "apng"]).arg(dst);
        }
        "webp" => {
            let vf = if hdr {
                format!("{tonemap},fps=15")
            } else {
                "fps=15".to_string()
            };
            cmd.args([
                "-vf",
                &vf,
                "-vcodec",
                "libwebp",
                "-lossless",
                "0",
                "-q:v",
                "80",
                "-loop",
                "0",
                "-an",
            ])
            .arg(dst);
        }
        _ => {
            // MP4 with HDR -> SDR tonemap
            cmd.args([
                "-vf",
                tonemap,
                "-c:v",
                "libx264",
                "-crf",
                "20",
                "-preset",
                "fast",
                "-c:a",
                "copy",
            ])
            .arg(dst);
        }
    }

    let status = cmd
        .status()
        .map_err(|e| CaptureError::Backend(format!("ffmpeg unavailable: {e}")))?;
    if !status.success() {
        return Err(CaptureError::Backend(format!(
            "ffmpeg transcode failed with {status}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_recording_state_contract() {
        let st = RecordingState {
            state: "recording".into(),
            pid: 42,
            wf_pid: 43,
            format: "mp4".into(),
            elapsed_sec: 14,
            limit_sec: 0,
            output_path: "/tmp/test.mp4".into(),
        };
        let raw = serde_json::to_string(&st).unwrap();
        let parsed: RecordingState = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed.state, "recording");
        assert_eq!(parsed.elapsed_sec, 14);
        assert_eq!(parsed.format, "mp4");
    }
}
