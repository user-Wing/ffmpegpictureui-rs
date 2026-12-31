use crate::settings::{Settings, TOOL_LABELS};
use std::path::PathBuf;
use std::process::{Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[derive(Clone, Debug, Default)]
pub struct ToolInfo {
    pub key: String,
    pub label: String,
    pub purpose: String,
    pub path: Option<PathBuf>,
    pub version: String,
    pub available: bool,
}

fn probe_version(path: &PathBuf, key: &str) -> String {
    let candidates: &[&str] = match key {
        "ffmpeg" | "ffprobe" => &["-version"],
        "exiftool" => &["-ver"],
        "cjxl" | "djxl" | "cjpegli" => &["--version"],
        _ => &["--version", "-version", "-h"],
    };
    for flag in candidates {
        let mut cmd = Command::new(path);
        cmd.arg(flag).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);
        if let Ok(out) = cmd.output() {
            let text = if out.stdout.is_empty() { String::from_utf8_lossy(&out.stderr).to_string() } else { String::from_utf8_lossy(&out.stdout).to_string() };
            if let Some(line) = text.lines().map(str::trim).find(|l| !l.is_empty()) {
                let clean = line.chars().take(64).collect::<String>();
                return clean;
            }
        }
    }
    String::new()
}

pub fn detect_all(settings: &Settings) -> Vec<ToolInfo> {
    let mut out = vec![];
    for (key, label, purpose) in TOOL_LABELS {
        let path = settings.tool(key);
        let version = path.as_ref().map(|p| probe_version(p, key)).unwrap_or_default();
        let available = path.as_ref().is_some_and(|p| {
            // A binary that exists but prints nothing on every probe may still be
            // usable (GUI-only helper); keep available=true if it launched.
            let mut cmd = Command::new(p);
            cmd.arg("-version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            #[cfg(windows)]
            cmd.creation_flags(0x0800_0000);
            cmd.status().is_ok() || !version.is_empty()
        });
        out.push(ToolInfo { key: (*key).into(), label: (*label).into(), purpose: (*purpose).into(), path, version, available });
    }
    out
}

pub fn short_version(info: &ToolInfo) -> String {
    if !info.available {
        return "未找到".into();
    }
    if info.version.is_empty() {
        return "已找到".into();
    }
    let v = info.version.replace("ffmpeg version ", "").replace("ffprobe version ", "");
    let first = v.split_whitespace().next().unwrap_or("");
    first.chars().take(16).collect()
}
