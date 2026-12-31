//! Bridge to the original C# conversion engine (PictureUiEngineHost).
//!
//! The GPUI layer is only the front end: every conversion and GainMap compose
//! job is delegated to the original QueueProcessor / GainMapComposeService so
//! the managed pixel colour engine, ICC generator, PNG cICP writer and
//! container ICC/CICP dual-write audit behave exactly as in the original app.

use crate::engine::{self, JobEvent};
use crate::model::{Options, PresetData};
use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct HostTools {
    pub ffmpeg_directory: Option<String>,
    pub exif_tool_path: Option<String>,
    pub jxl_lib_dir: Option<String>,
    pub windows_artifacts_dir: Option<String>,
    pub dng_tool_path: Option<String>,
    pub png_optimizer_path: Option<String>,
    pub cjxl_path: Option<String>,
    pub cjpegli_path: Option<String>,
    pub avifenc_path: Option<String>,
    pub jxr_path: Option<String>,
    pub cache_directory: Option<String>,
    pub priority: u32,
    pub auto_use_simd: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct HostJob {
    pub input_path: String,
    pub output_path: String,
    pub input_base_dir: Option<String>,
    pub replace_source: bool,
    pub gain_map_reference_path: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct HostCompose {
    pub sdr_path: String,
    pub hdr_path: String,
    pub output_path: String,
    pub format: String,
    pub encoder: String,
    pub metadata: String,
    pub base_quality: i32,
    pub gain_quality: i32,
    pub peak_nits: i32,
    pub multi_channel: bool,
    pub downsample: i32,
    pub base_gamut: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
struct HostSpec {
    mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    preset: Option<PresetData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    job: Option<HostJob>,
    #[serde(skip_serializing_if = "Option::is_none")]
    compose: Option<HostCompose>,
    tools: HostTools,
}

#[derive(Clone, Debug, Default)]
struct DoneInfo {
    ok: bool,
    status: String,
    exit_code: Option<i32>,
    error: Option<String>,
    command: Option<String>,
    output: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct HostRun {
    done: Option<DoneInfo>,
    preview: Option<String>,
    preview_error: Option<String>,
    exit_code: Option<i32>,
    stderr_tail: String,
}

fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_else(|| PathBuf::from("."))
}

/// Locate the bundled engine directory (host executable + PLAN tool folder).
pub fn engine_dir() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = vec![];
    if let Ok(v) = std::env::var("PICTUREUI_ENGINE_DIR") {
        if !v.trim().is_empty() { candidates.push(PathBuf::from(v)); }
    }
    candidates.push(exe_dir().join("engine"));
    candidates.push(exe_dir().join("..").join("engine"));
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("engine"));
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("dist").join("ffmpegpictureui").join("engine"));
    candidates.into_iter().find(|d| d.join("PictureUiEngineHost.exe").is_file() && d.join("PLAN").is_dir())
}

pub fn available() -> bool { engine_dir().is_some() }

pub fn disable_via_env() -> bool {
    std::env::var("PICTUREUI_RUST_ENGINE").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

fn parent_string(path: Option<&String>) -> Option<String> {
    let p = path?.trim();
    if p.is_empty() { return None; }
    Path::new(p).parent().map(|d| d.to_string_lossy().to_string()).filter(|s| !s.is_empty())
}

impl HostTools {
    pub fn from_settings(settings: &Settings) -> Self {
        let raw = |name: &str| settings.tool_paths.get(name).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let ffmpeg = raw("ffmpeg");
        let ffmpeg_directory = if !settings.ffmpeg_dir.trim().is_empty() {
            Some(settings.ffmpeg_dir.trim().to_string())
        } else { parent_string(ffmpeg.as_ref()) };
        let cjxl = raw("cjxl");
        let djxl = raw("djxl");
        let cjpegli = raw("cjpegli");
        let jxl_lib_dir = parent_string(cjxl.as_ref()).or_else(|| parent_string(djxl.as_ref())).or_else(|| parent_string(cjpegli.as_ref()));
        let jxr = raw("JxrEncApp");
        let avifenc = raw("avifenc");
        let oxipng = raw("oxipng");
        let windows_artifacts_dir = parent_string(jxr.as_ref()).or_else(|| parent_string(avifenc.as_ref())).or_else(|| parent_string(oxipng.as_ref()));
        HostTools {
            ffmpeg_directory,
            exif_tool_path: raw("exiftool"),
            jxl_lib_dir,
            windows_artifacts_dir,
            dng_tool_path: raw("dngtool"),
            png_optimizer_path: oxipng,
            cjxl_path: cjxl,
            cjpegli_path: cjpegli,
            avifenc_path: avifenc,
            jxr_path: jxr,
            cache_directory: if settings.cache_dir.trim().is_empty() { None } else { Some(settings.cache_dir.trim().to_string()) },
            priority: settings.priority,
            auto_use_simd: false,
        }
    }
}

fn unique() -> u64 {
    static N: AtomicU64 = AtomicU64::new(0);
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    t ^ N.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

fn kill_tree(pid: u32) {
    let mut cmd = Command::new("taskkill");
    cmd.args(["/PID", &pid.to_string(), "/T", "/F"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let _ = cmd.status();
}

fn parse_done(v: &Value) -> DoneInfo {
    DoneInfo {
        ok: v.get("ok").and_then(Value::as_bool).unwrap_or(false),
        status: v.get("status").and_then(Value::as_str).unwrap_or("").to_string(),
        exit_code: v.get("exitCode").and_then(Value::as_i64).map(|n| n as i32),
        error: v.get("error").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string),
        command: v.get("command").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string),
        output: v.get("output").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string),
    }
}

fn run_host(
    settings: &Settings,
    engine: &Path,
    spec: &HostSpec,
    cancel: &AtomicBool,
    on_event: &mut dyn FnMut(&Value),
) -> Result<HostRun, String> {
    let host = engine.join("PictureUiEngineHost.exe");
    let spec_dir = settings.cache_root();
    fs::create_dir_all(&spec_dir).map_err(|e| format!("无法创建宿主临时目录：{e}"))?;
    let spec_path = spec_dir.join(format!("engine-spec-{}-{}.json", std::process::id(), unique()));
    let text = serde_json::to_vec(spec).map_err(|e| format!("无法序列化引擎规格：{e}"))?;
    fs::write(&spec_path, &text).map_err(|e| format!("无法写入引擎规格：{e}"))?;

    let mut cmd = Command::new(&host);
    cmd.arg("--spec").arg(&spec_path)
        .env("FFMPEGGUI_PLAN_DIR", engine.join("PLAN"))
        .env("FFMPEGGUI_EXT_SEARCH_DIRS", engine.join("PLAN"))
        .current_dir(engine)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        let mut flags = 0x0800_0000u32;
        flags |= match settings.priority {
            0 => 0x0000_0040, 1 => 0x0000_4000, 3 => 0x0000_8000, 4 => 0x0000_0080, _ => 0,
        };
        cmd.creation_flags(flags);
    }
    let mut child = cmd.spawn().map_err(|e| format!("无法启动原版引擎宿主（{}）：{e}", host.display()))?;
    let stdout = child.stdout.take().ok_or_else(|| "宿主 stdout 不可用".to_string())?;
    let stderr = child.stderr.take().ok_or_else(|| "宿主 stderr 不可用".to_string())?;
    let (line_tx, line_rx) = mpsc::channel::<String>();
    let out_thread = thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) { let _ = line_tx.send(line); }
    });
    let err_thread = thread::spawn(move || {
        let mut tail: VecDeque<String> = VecDeque::new();
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            tail.push_back(line);
            if tail.len() > 100 { tail.pop_front(); }
        }
        tail.into_iter().collect::<Vec<_>>().join("\n")
    });
    let mut run = HostRun::default();
    let mut cancelled = false;
    let mut process_event = |line: &str| {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return };
        match v.get("type").and_then(Value::as_str).unwrap_or("") {
            "done" => run.done = Some(parse_done(&v)),
            "preview" => run.preview = v.get("command").and_then(Value::as_str).map(str::to_string),
            "preview_error" => run.preview_error = v.get("error").and_then(Value::as_str).map(str::to_string),
            _ => {}
        }
        on_event(&v);
    };
    loop {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            kill_tree(child.id());
            let _ = child.kill();
            break;
        }
        match line_rx.recv_timeout(Duration::from_millis(80)) {
            Ok(line) => process_event(&line),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Ok(Some(status)) = child.try_wait() {
                    while let Ok(line) = line_rx.try_recv() { process_event(&line); }
                    run.exit_code = status.code();
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let status = child.wait().ok();
                run.exit_code = status.and_then(|s| s.code());
                break;
            }
        }
    }
    if cancelled {
        let _ = child.wait();
    } else if run.exit_code.is_none() {
        let status = child.wait().ok();
        run.exit_code = status.and_then(|s| s.code());
        while let Ok(line) = line_rx.try_recv() { process_event(&line); }
    }
    let _ = out_thread.join();
    run.stderr_tail = err_thread.join().unwrap_or_default();
    let _ = fs::remove_file(&spec_path);
    if cancelled { return Err("已取消".into()); }
    Ok(run)
}

fn host_output_for(options: &Options, output: &Path) -> PathBuf {
    // The original engine appends ".png" itself when AppendPngExtension is on.
    if options.append_png_ext && matches!(options.format.as_str(), "jxl" | "avif") {
        if output.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
            let mut p = output.to_path_buf();
            p.set_extension("");
            return p;
        }
    }
    output.to_path_buf()
}

fn tail_error(run: &HostRun) -> String {
    let mut msg = String::new();
    if let Some(d) = &run.done {
        if let Some(e) = &d.error { msg.push_str(e); }
    }
    if msg.is_empty() { msg = format!("原版引擎宿主异常退出（退出码 {:?}）", run.exit_code); }
    if !run.stderr_tail.trim().is_empty() {
        msg.push_str("\n--- engine-host stderr ---\n");
        msg.push_str(run.stderr_tail.trim());
    }
    msg
}

pub fn run_convert(
    settings: &Settings,
    input: &Path,
    output: &Path,
    base_dir: Option<&Path>,
    options: &Options,
    replace_source: bool,
    cancel: &AtomicBool,
    tx: &mpsc::Sender<JobEvent>,
) -> Result<(), String> {
    let engine = engine_dir().ok_or_else(|| "原版引擎宿主不存在（engine/PictureUiEngineHost.exe）".to_string())?;
    if output.exists() && !options.allow_overwrite && !replace_source {
        return Err(format!("输出文件已存在，已按「不覆盖已有文件」设置跳过：{}", output.display()));
    }
    let probe = engine::probe(settings, input).ok();
    if let Some(p) = &probe { let _ = tx.send(JobEvent::Info(p.clone())); }
    let spec = HostSpec {
        mode: "convert".into(),
        preset: Some(PresetData::from(options)),
        job: Some(HostJob {
            input_path: input.to_string_lossy().to_string(),
            output_path: host_output_for(options, output).to_string_lossy().to_string(),
            input_base_dir: base_dir.map(|p| p.to_string_lossy().to_string()),
            replace_source,
            gain_map_reference_path: None,
        }),
        compose: None,
        tools: HostTools::from_settings(settings),
    };
    let duration = probe.as_ref().map(|p| p.duration).unwrap_or(0.0);
    let mut on_event = |v: &Value| {
        match v.get("type").and_then(Value::as_str).unwrap_or("") {
            "log" => {
                if let Some(line) = v.get("line").and_then(Value::as_str) {
                    let _ = tx.send(JobEvent::Log(line.to_string()));
                }
            }
            "status" => {
                let status = v.get("status").and_then(Value::as_str).unwrap_or("");
                if !status.is_empty() && status != "待处理" {
                    let _ = tx.send(JobEvent::Progress { percent: Some(25.0), out_time: 0.0, speed: status.to_string(), duration });
                }
            }
            "done" => {
                if let Some(cmd) = v.get("command").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    let _ = tx.send(JobEvent::Command(cmd.to_string()));
                }
            }
            _ => {}
        }
    };
    let run = run_host(settings, &engine, &spec, cancel, &mut on_event)?;
    if cancel.load(Ordering::Relaxed) { return Err("已取消".into()); }
    match &run.done {
        Some(d) if d.ok => {
            let _ = tx.send(JobEvent::Progress { percent: Some(100.0), out_time: duration, speed: String::new(), duration });
            Ok(())
        }
        Some(d) => Err(if let Some(e) = &d.error { e.clone() } else { tail_error(&run) }),
        None => Err(tail_error(&run)),
    }
}

/// Compose a pair with the original pure-managed GainMapComposeService.
pub fn run_compose(
    settings: &Settings,
    compose: &HostCompose,
    cancel: &AtomicBool,
    log: &mut dyn FnMut(String),
) -> Result<(), String> {
    let engine = engine_dir().ok_or_else(|| "原版引擎宿主不存在（engine/PictureUiEngineHost.exe）".to_string())?;
    let spec = HostSpec {
        mode: "compose".into(),
        preset: None,
        job: None,
        compose: Some(compose.clone()),
        tools: HostTools::from_settings(settings),
    };
    let mut on_event = |v: &Value| {
        match v.get("type").and_then(Value::as_str).unwrap_or("") {
            "log" => {
                if let Some(line) = v.get("line").and_then(Value::as_str) { log(line.to_string()); }
            }
            _ => {}
        }
    };
    let run = run_host(settings, &engine, &spec, cancel, &mut on_event)?;
    if cancel.load(Ordering::Relaxed) { return Err("已取消".into()); }
    match &run.done {
        Some(d) if d.ok => Ok(()),
        Some(d) => Err(d.error.clone().unwrap_or_else(|| tail_error(&run))),
        None => Err(tail_error(&run)),
    }
}

/// Exact command preview from the original engine (falls back silently if the
/// original preview helper cannot run headlessly).
pub fn preview(
    settings: &Settings,
    input: &Path,
    output: &Path,
    base_dir: Option<&Path>,
    options: &Options,
    replace_source: bool,
) -> Option<Result<String, String>> {
    let engine = engine_dir()?;
    let spec = HostSpec {
        mode: "preview".into(),
        preset: Some(PresetData::from(options)),
        job: Some(HostJob {
            input_path: input.to_string_lossy().to_string(),
            output_path: host_output_for(options, output).to_string_lossy().to_string(),
            input_base_dir: base_dir.map(|p| p.to_string_lossy().to_string()),
            replace_source,
            gain_map_reference_path: None,
        }),
        compose: None,
        tools: HostTools::from_settings(settings),
    };
    let cancel = AtomicBool::new(false);
    let run = run_host(settings, &engine, &spec, &cancel, &mut |_| {}).ok()?;
    if let Some(cmd) = run.preview { Some(Ok(cmd)) } else if let Some(err) = run.preview_error { Some(Err(err)) } else { None }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SelfCheck {
    pub plan: String,
    pub ffmpeg: String,
    pub cjxl: bool,
    pub djxl: bool,
    pub cjpegli: bool,
    pub jxr: bool,
    pub exiftool: bool,
    pub dngtool: bool,
}

/// Query the engine host for tool detection state (used by diagnostics/tests).
pub fn selfcheck(settings: &Settings) -> Option<SelfCheck> {
    let engine = engine_dir()?;
    let mut cmd = Command::new(engine.join("PictureUiEngineHost.exe"));
    cmd.arg("--selfcheck")
        .env("FFMPEGGUI_PLAN_DIR", engine.join("PLAN"))
        .env("FFMPEGGUI_EXT_SEARCH_DIRS", engine.join("PLAN"))
        .current_dir(&engine)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = cmd.output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().find(|l| l.contains("\"selfcheck\""))?;
    serde_json::from_str::<Value>(line).ok().and_then(|v| {
        Some(SelfCheck {
            plan: v.get("plan")?.as_str()?.to_string(),
            ffmpeg: v.get("ffmpeg")?.as_str()?.to_string(),
            cjxl: v.get("cjxl")?.as_bool()?, djxl: v.get("djxl")?.as_bool()?, cjpegli: v.get("cjpegli")?.as_bool()?,
            jxr: v.get("jxr")?.as_bool()?, exiftool: v.get("exiftool")?.as_bool()?, dngtool: v.get("dngtool")?.as_bool()?,
        })
    })
}
