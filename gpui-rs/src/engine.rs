//! Conversion backend. Every command is assembled as argv (never through a
//! shell), executed by worker threads and reported through `JobEvent`.

use crate::model::{map_jpegli_distance, map_jxl_distance, Options};
use crate::settings::Settings;
use serde_json::Value;
use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

static EXECUTION_PRIORITY: AtomicU32 = AtomicU32::new(3);

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct ProbeInfo {
    pub width: u32,
    pub height: u32,
    pub pix_fmt: String,
    pub codec: String,
    pub format_name: String,
    pub duration: f64,
    pub frames: u64,
    pub bit_depth: u32,
    pub has_alpha: bool,
    pub color_space: String,
    pub color_primaries: String,
    pub color_transfer: String,
    pub color_range: String,
    pub fps: f64,
    pub size: u64,
    pub bit_rate: u64,
}

#[derive(Clone, Debug)]
pub enum JobEvent {
    Log(String),
    Command(String),
    Info(ProbeInfo),
    Progress { percent: Option<f32>, out_time: f64, speed: String, duration: f64 },
    Done(Result<(), String>),
}

fn parse_fraction(s: &str) -> f64 {
    if let Some((a, b)) = s.split_once('/') {
        let a: f64 = a.parse().unwrap_or(0.0);
        let b: f64 = b.parse().unwrap_or(1.0);
        if b > 0.0 { a / b } else { 0.0 }
    } else {
        s.parse().unwrap_or(0.0)
    }
}

fn vstr(v: &Value, key: &str) -> String {
    match &v[key] {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

pub fn parse_pix_fmt_depth(pix: &str) -> u32 {
    if pix.contains("16") || pix.ends_with("48le") || pix.ends_with("48be") || pix.ends_with("64le") || pix.ends_with("64be") {
        16
    } else if pix.contains("12") || pix.ends_with("36le") { 12 }
    else if pix.contains("10") { 10 }
    else if pix.starts_with("gbrpf") || pix.starts_with("gbrapf") || pix.contains("f32") || pix.contains("f16") { 16 }
    else if pix.contains("9") { 9 }
    else { 8 }
}

fn pix_has_alpha(pix: &str) -> bool {
    pix == "pal8" || pix.contains("rgba") || pix.contains("bgra") || pix.contains("argb") || pix.contains("abgr")
        || pix.contains("yuva") || pix.contains("gbrap") || pix.contains("ya8") || pix.contains("ya16")
        || pix.starts_with("ya") || pix.contains("rgba64")
}

pub fn probe(settings: &Settings, input: &Path) -> Result<ProbeInfo, String> {
    let ffprobe = settings.ffprobe();
    let mut cmd = Command::new(&ffprobe);
    cmd.args([
        "-v", "error", "-select_streams", "v:0", "-show_entries",
        "stream=width,height,pix_fmt,codec_name,color_space,color_primaries,color_transfer,color_range,avg_frame_rate,r_frame_rate,nb_frames,duration,bit_rate:format=duration,format_name,size,bit_rate",
        "-of", "json",
    ])
    .arg(input)
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = cmd.output().map_err(|e| format!("无法运行 ffprobe（{}）：{e}", ffprobe.display()))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail = err.lines().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ");
        return Err(format!("ffprobe 失败：{}", if tail.is_empty() { "未知错误".into() } else { tail }));
    }
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|e| format!("ffprobe 输出无法解析：{e}"))?;
    let stream = v["streams"].get(0).cloned().unwrap_or(Value::Null);
    let format = &v["format"];
    let mut info = ProbeInfo::default();
    info.width = vstr(&stream, "width").parse().unwrap_or(0);
    info.height = vstr(&stream, "height").parse().unwrap_or(0);
    info.pix_fmt = vstr(&stream, "pix_fmt");
    info.codec = vstr(&stream, "codec_name");
    info.format_name = vstr(format, "format_name");
    info.duration = vstr(format, "duration").parse::<f64>().ok()
        .or_else(|| vstr(&stream, "duration").parse::<f64>().ok()).unwrap_or(0.0);
    info.frames = vstr(&stream, "nb_frames").parse().unwrap_or(0);
    info.bit_depth = parse_pix_fmt_depth(&info.pix_fmt);
    info.has_alpha = pix_has_alpha(&info.pix_fmt);
    info.color_space = vstr(&stream, "color_space");
    info.color_primaries = vstr(&stream, "color_primaries");
    info.color_transfer = vstr(&stream, "color_transfer");
    info.color_range = vstr(&stream, "color_range");
    let fps = vstr(&stream, "avg_frame_rate");
    info.fps = if fps.is_empty() || fps == "0/0" { parse_fraction(&vstr(&stream, "r_frame_rate")) } else { parse_fraction(&fps) };
    info.size = vstr(format, "size").parse().unwrap_or(0);
    info.bit_rate = vstr(format, "bit_rate").parse().unwrap_or(0);
    if info.width == 0 || info.height == 0 {
        return Err("未探测到视频 / 图像流".into());
    }
    Ok(info)
}

pub fn encode_ext(format: &str) -> &'static str {
    match format {
        "jpegli" => "jpg",
        "apng" => "png",
        "jpeg" => "jpg",
        "tif" => "tiff",
        f => match f {
            "jpg" => "jpg", "png" => "png", "webp" => "webp", "avif" => "avif", "jxl" => "jxl",
            "tiff" => "tiff", "jxr" => "jxr", "gif" => "gif", "webm" => "webm", "dng" => "dng",
            "bmp" => "bmp",
            _ => "jpg",
        },
    }
}

pub fn output_path(input: &Path, settings: &Settings, o: &Options, base_dir: Option<&Path>) -> PathBuf {
    let ext = encode_ext(&o.format);
    let stem = input.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let mut file_name = format!("{stem}.{ext}");
    if o.append_png_ext && matches!(o.format.as_str(), "jxl" | "avif") {
        file_name.push_str(".png");
    }
    let out_dir = settings.output_dir.trim();
    if out_dir.is_empty() {
        return input.parent().unwrap_or_else(|| Path::new(".")).join(file_name);
    }
    let base = PathBuf::from(out_dir);
    if settings.preserve_structure {
        if let Some(root) = base_dir {
            if let Ok(rel) = input.strip_prefix(root) {
                if let Some(parent) = rel.parent() {
                    let root_name = root.file_name();
                    let mut dest = base.clone();
                    if let Some(name) = root_name {
                        if !parent.as_os_str().is_empty() {
                            dest.push(name);
                            dest.push(parent);
                        } else {
                            dest.push(name);
                        }
                    } else {
                        dest.push(parent);
                    }
                    return dest.join(file_name);
                }
            }
        }
    }
    base.join(file_name)
}

pub fn quote_arg(a: &str) -> String {
    if a.is_empty() { return "\"\"".into(); }
    if !a.chars().any(|c| c.is_whitespace() || "\"&|<>^()".contains(c)) { return a.into(); }
    let mut out = String::from("\"");
    let mut backslashes = 0;
    for c in a.chars() {
        if c == '\\' {
            backslashes += 1;
        } else if c == '"' {
            out.push_str(&"\\".repeat(backslashes * 2 + 1));
            out.push('"');
            backslashes = 0;
        } else {
            if backslashes > 0 { out.push_str(&"\\".repeat(backslashes)); backslashes = 0; }
            out.push(c);
        }
    }
    if backslashes > 0 { out.push_str(&"\\".repeat(backslashes * 2)); }
    out.push('"');
    out
}

fn display_cmd(program: &Path, args: &[String]) -> String {
    let mut s = quote_arg(&program.to_string_lossy());
    for a in args {
        s.push(' ');
        s.push_str(&quote_arg(a));
    }
    s
}

#[derive(Clone, Debug)]
pub struct Step {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub progress: bool,
    pub label: &'static str,
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub steps: Vec<Step>,
    pub preview: String,
    pub warnings: Vec<String>,
    /// Encoding output is written here and atomically moved to the final path.
    pub temp_output: Option<PathBuf>,
    pub final_output: Option<PathBuf>,
    pub post_notes: Vec<String>,
}

struct Ctx<'a> {
    settings: &'a Settings,
    input: &'a Path,
    working_input: PathBuf,
    final_output: &'a Path,
    temp_output: PathBuf,
    options: &'a Options,
    probe: &'a ProbeInfo,
    task_dir: &'a Path,
    preview_only: bool,
    warnings: Vec<String>,
    steps: Vec<Step>,
}

fn program_exists(p: &Path) -> bool {
    if p.components().count() > 1 || p.is_absolute() {
        p.is_file()
    } else {
        true
    }
}

fn push_warn(ctx: &mut Ctx, s: impl Into<String>) {
    let s = s.into();
    if !ctx.warnings.contains(&s) { ctx.warnings.push(s); }
}

fn ffmpeg_step(ctx: &mut Ctx, ffmpeg: &Path, args: Vec<String>, label: &'static str) {
    let mut full = vec!["-hide_banner".to_string()];
    if ctx.preview_only {
        // preview text should remain readable; progress flags are added at run time
    } else {
        full.push("-nostats".into());
    }
    full.extend(args);
    ctx.steps.push(Step { program: ffmpeg.to_path_buf(), args: full, progress: true, label });
}

fn tool_or_err(settings: &Settings, name: &str, hint: &str) -> Result<PathBuf, String> {
    settings.tool(name).ok_or_else(|| format!("未找到 {name}。{hint}（可在「设置 → 外部工具」中指定路径）"))
}

fn chroma_j(pix: &str) -> &'static str {
    if pix.contains("444") { "4:4:4" } else if pix.contains("422") { "4:2:2" } else { "4:2:0" }
}

fn ffmpeg_chroma_suffix(chroma: &str) -> &'static str {
    match chroma { "4:4:4" | "444" => "444", "4:2:2" | "422" => "422", _ => "420" }
}

fn ffmpeg_pix_fmt(ctx: &mut Ctx, fmt: &str, bit_depth: u32) -> Option<String> {
    let o = ctx.options;
    let alpha = ctx.probe.has_alpha;
    let gray = ctx.probe.pix_fmt.starts_with("gray") || ctx.probe.pix_fmt.starts_with("ya") && !ctx.probe.pix_fmt.contains("rgb") && !ctx.probe.pix_fmt.contains("bgr");
    let bd = bit_depth;
    let cs = ffmpeg_chroma_suffix(if o.chroma == "auto" {
        if fmt == "avif" && o.encoder.starts_with("libsvt") { "420" } else if fmt == "jpg" || fmt == "webp" { "420" } else { "444" }
    } else { &o.chroma });
    match fmt {
        "png" | "apng" => {
            if fmt == "apng" || bd <= 8 {
                Some(match (alpha, gray) { (true, true) => "ya8", (true, false) => "rgba", (false, true) => "gray", _ => "rgb24" }.into())
            } else {
                Some(match (alpha, gray) { (true, true) => "ya16be", (true, false) => "rgba64be", (false, true) => "gray16be", _ => "rgb48be" }.into())
            }
        }
        "tiff" => {
            if bd <= 8 {
                Some(match (alpha, gray) { (true, true) => "ya8", (true, false) => "rgba", (false, true) => "gray", _ => "rgb24" }.into())
            } else {
                Some(match (alpha, gray) { (true, true) => "ya16le", (true, false) => "rgba64le", (false, true) => "gray16le", _ => "rgb48le" }.into())
            }
        }
        "jpg" => {
            if gray { Some("gray".into()) } else { Some(format!("yuvj{cs}p")) }
        }
        "webp" => {
            if o.lossless {
                Some(if alpha { "bgra".into() } else { "bgr24".into() })
            } else if alpha {
                Some("yuva420p".into())
            } else {
                Some(format!("yuv{}p", if cs == "444" || cs == "422" { cs } else { "420" }))
            }
        }
        "avif" => {
            let depth = if bd >= 10 { "10le" } else { "" };
            let cs = if o.encoder.starts_with("libsvt") { "420" } else { cs };
            if alpha {
                Some(format!("yuva{cs}p{depth}"))
            } else {
                Some(format!("yuv{cs}p{depth}"))
            }
        }
        "jxl" => Some(match (alpha, bd >= 12) { (true, true) => "rgba64le", (true, false) => "rgba", (false, true) => "rgb48le", _ => "rgb24" }.into()),
        "webm" => Some("yuva420p".into()),
        "gif" => None,
        "bmp" => {
            if alpha { Some("bgra".into()) } else if gray { Some("gray".into()) } else { Some("bgr24".into()) }
        }
        "jxr" => None,
        _ => None,
    }
}

fn resolve_bit_depth(ctx: &Ctx) -> u32 {
    let o = ctx.options;
    let req = match o.bit_depth.as_str() { "8" => 8, "10" => 10, "12" => 12, "16" => 16, _ => ctx.probe.bit_depth.max(8) };
    let cap = match o.format.as_str() {
        "jpg" | "gif" | "webm" => 8,
        "apng" | "webp" => 8,
        "avif" => 10,
        "png" | "tiff" => 16,
        "jxl" => 16,
        "jxr" => 16,
        _ => 16,
    };
    req.min(cap).max(8)
}

fn input_color_args(ctx: &Ctx) -> Vec<String> {
    let o = ctx.options;
    let mut v = vec![];
    if o.color_primaries != "auto" && !o.color_primaries.is_empty() {
        v.extend(["-color_primaries".into(), o.color_primaries.clone()]);
    }
    if o.color_trc != "auto" && !o.color_trc.is_empty() {
        v.extend(["-color_trc".into(), o.color_trc.clone()]);
    }
    if o.color_matrix != "auto" && !o.color_matrix.is_empty() && !matches!(o.format.as_str(), "png" | "apng" | "tiff" | "jxl" | "jpg") {
        v.extend(["-colorspace".into(), o.color_matrix.clone()]);
    }
    v
}

fn ffmpeg_token_z(v: &str) -> Option<&'static str> {
    match v {
        "bt709" => Some("bt709"),
        "bt2020" => Some("bt2020"),
        "smpte432" => Some("smpte432"),
        "smpte2084" => Some("smpte2084"),
        "arib-std-b67" => Some("arib-std-b67"),
        "iec61966-2-1" | "srgb" => Some("iec61966-2-1"),
        "linear" => Some("linear"),
        "bt2020nc" => Some("bt2020nc"),
        "bt470bg" => Some("bt470bg"),
        "smpte170m" => Some("smpte170m"),
        "bt709nc" => Some("bt709"),
        _ => None,
    }
}

fn color_filter(ctx: &mut Ctx) -> Option<String> {
    let o = ctx.options;
    if !o.use_advanced_color { return None; }
    let target_prim = if o.color_primaries != "auto" { ffmpeg_token_z(&o.color_primaries) } else { None };
    let target_trc = if o.color_trc != "auto" { ffmpeg_token_z(&o.color_trc) } else { None };
    let target_mat = if o.color_matrix != "auto" { ffmpeg_token_z(&o.color_matrix) } else { None };
    let src_prim = if o.color_primaries != "auto" && ctx.probe.color_primaries.is_empty() { target_prim } else { ffmpeg_token_z(&ctx.probe.color_primaries) };
    let src_trc = if o.color_trc != "auto" && ctx.probe.color_transfer.is_empty() { target_trc } else { ffmpeg_token_z(&ctx.probe.color_transfer) };
    let src_mat = ffmpeg_token_z(&ctx.probe.color_space);
    let is_hdr_src = matches!(ctx.probe.color_transfer.as_str(), "smpte2084" | "arib-std-b67")
        || matches!(src_trc, Some("smpte2084") | Some("arib-std-b67"));
    let is_hdr_target = matches!(target_trc, Some("smpte2084") | Some("arib-std-b67"));
    let legacy_rgb_fmt = matches!(o.format.as_str(), "png" | "tiff" | "jxl" | "apng" | "gif");
    if target_prim.is_none() && target_trc.is_none() && target_mat.is_none() && !is_hdr_src {
        return None;
    }
    // Nothing to do when source metadata already matches the requested target.
    if src_prim == target_prim && src_trc == target_trc && (src_mat == target_mat || legacy_rgb_fmt) && target_prim.is_some() {
        return None;
    }
    let sp = src_prim.or(target_prim).unwrap_or("bt709");
    let st = src_trc.or(target_trc).unwrap_or("bt709");
    let sm = src_mat.or(target_mat).unwrap_or(if matches!(sp, "bt2020") { "bt2020nc" } else { "bt709" });
    let tp = target_prim.unwrap_or(sp);
    let tt = target_trc.unwrap_or(if is_hdr_src && !is_hdr_target { "iec61966-2-1" } else { st });
    let tm = target_mat.unwrap_or(if legacy_rgb_fmt { sm } else { sm });
    let mut chain = String::new();
    if is_hdr_src && !is_hdr_target {
        let curve = match o.color_tone_map.as_str() {
            "hable" => "hable", "reinhard" => "reinhard", "mobius" => "mobius", "none" => "clip",
            _ => "mobius",
        };
        chain.push_str(&format!(
            "zscale=t=linear:npl=100,format=gbrpf32le,zscale=p={tp}:t={tt}:m={tm},tonemap=tonemap={curve}:desat=0,zscale=t={tt}:m={tm}:r=tv"
        ));
        if tt == "bt709" && tp == "bt709" && target_mat.is_none() {
            // tonemap already produces target transfer/primaries
        }
    } else {
        let mut z = format!("zscale=p={tp}:t={tt}:m={tm}");
        if sp != tp { z = format!("zscale=primariesin={sp}:p={tp}:t={tt}:m={tm}"); }
        z.push_str(":rin=full");
        if st != tt || sp != tp || sm != tm { chain = z; } else { return None; }
    }
    if chain.is_empty() { None } else { Some(chain) }
}

fn scale_filter(ctx: &Ctx) -> Option<String> {
    let o = ctx.options;
    let (w, h) = (ctx.probe.width as f64, ctx.probe.height as f64);
    let mut target: Option<(u32, u32)> = None;
    if o.enable_max_dimension && o.max_dimension > 0 && w.max(h) > o.max_dimension as f64 {
        let n = o.max_dimension as f64;
        let (tw, th) = if w >= h { (n, (h * n / w).round()) } else { ((w * n / h).round(), n) };
        target = Some(((tw as u32).max(2) & !1, (th as u32).max(2) & !1));
    }
    if o.is_animation() && o.anim_scale_w > 0 && o.anim_scale_w as f64 != w {
        let tw = o.anim_scale_w;
        let th = (h * tw as f64 / w).round() as u32;
        target = Some((tw.max(2) & !1, th.max(2) & !1));
    }
    target.map(|(tw, th)| format!("scale={tw}:{th}:flags=lanczos"))
}

fn video_filters(ctx: &mut Ctx) -> Option<String> {
    let o = ctx.options;
    let mut parts: Vec<String> = vec![];
    if let Some(s) = scale_filter(ctx) { parts.push(s); }
    if o.is_animation() && o.format != "webm" {
        if let Some(fps) = o.anim_fps { parts.push(format!("fps={fps}")); }
    }
    if o.format == "webm" {
        let src_fps = if ctx.probe.fps > 0.0 { ctx.probe.fps } else { 30.0 };
        let fps = o.anim_fps.map(|f| f.min(30) as f64).unwrap_or(src_fps.min(30.0));
        if (fps - src_fps).abs() > 0.01 || w_fps_gt(ctx.probe.fps, 30.0) {
            parts.push(format!("fps={}", fps.round().max(1.0)));
        }
        let (w, h) = (ctx.probe.width as f64, ctx.probe.height as f64);
        if w.max(h) > 512.0 {
            let (tw, th) = if w >= h { (512.0, (h * 512.0 / w).floor()) } else { ((w * 512.0 / h).floor(), 512.0) };
            parts.push(format!("scale={}:{}:flags=lanczos", ((tw as u32).max(2)) & !1, ((th as u32).max(2)) & !1));
        }
    }
    if let Some(c) = color_filter(ctx) {
        // Color conversion should follow scaling; zscale refuses odd dimensions on YUV.
        let c = c.replace("zscale=", "zscale=w=iw:h=ih:filter=bilinear:");
        parts.push(c);
    }
    if o.format == "gif" && o.gif_palette {
        let head = if parts.is_empty() { String::new() } else { format!("{},", parts.join(",")) };
        let dither = if o.gif_dither { "=dither=bayer:bayer_scale=5:diff_mode=rectangle" } else { "=dither=none" };
        return Some(format!("{head}split[s0][s1];[s0]palettegen=reserve_transparent=1[p];[s1][p]paletteuse{dither}"));
    }
    if parts.is_empty() { None } else { Some(parts.join(",")) }
}

fn w_fps_gt(fps: f64, limit: f64) -> bool { fps > limit + 0.01 }

fn encoder_options(ctx: &mut Ctx, args: &mut Vec<String>, fmt: &str, pix_fmt: Option<&str>) {
    let o = ctx.options;
    let q = o.quality.clamp(0, 100);
    match fmt {
        "jpg" => {
            let enc = if o.encoder.is_empty() { "mjpeg".to_string() } else { o.encoder.clone() };
            args.extend(["-c:v".into(), enc]);
            args.extend(["-q:v".into(), format!("{}", (2.0 + (100 - q) as f64 * 29.0 / 100.0).round().clamp(2.0, 31.0))]);
            args.extend(["-huffman".into(), if o.jpeg_huffman == "default" { "0".into() } else { "1".into() }]);
            if o.jpeg_dct != "auto" && !o.jpeg_dct.is_empty() {
                args.extend(["-dct".into(), o.jpeg_dct.clone()]);
            }
        }
        "png" => {
            args.extend(["-c:v".into(), "png".into()]);
            let lvl = if o.lossless { 0 } else { ((100 - q) as f64 * 9.0 / 100.0).round() as i32 };
            args.extend(["-compression_level".into(), lvl.clamp(0, 9).to_string()]);
            if !o.png_pred.is_empty() && o.png_pred != "auto" {
                args.extend(["-pred".into(), o.png_pred.clone()]);
            }
            if o.png_dpi > 0 { args.extend(["-dpi".into(), o.png_dpi.to_string()]); }
        }
        "apng" => {
            args.extend(["-c:v".into(), "apng".into()]);
            let lvl = if o.lossless { 0 } else { ((100 - q) as f64 * 9.0 / 100.0).round() as i32 };
            args.extend(["-compression_level".into(), lvl.clamp(0, 9).to_string()]);
            if !o.png_pred.is_empty() && o.png_pred != "auto" { args.extend(["-pred".into(), o.png_pred.clone()]); }
            if o.anim_loop >= 0 {
                args.extend(["-plays".into(), o.anim_loop.min(65535).to_string()]);
            }
            args.extend(["-f".into(), "apng".into()]);
        }
        "webp" => {
            args.extend(["-c:v".into(), if o.is_animation() { "libwebp_anim" } else { "libwebp" }.into()]);
            if o.lossless {
                args.extend(["-lossless".into(), "1".into(), "-q:v".into(), "100".into(), "-compression_level".into(), o.webp_compression.min(6).to_string()]);
                if matches!(o.webp_preset.as_str(), "default" | "none") {
                    args.extend(["-preset".into(), o.webp_preset.clone()]);
                } else if !o.webp_preset.is_empty() {
                    push_warn(ctx, "WebP 无损模式下已忽略 picture/photo 预设（预设只配置有损量化）");
                }
            } else {
                args.extend(["-q:v".into(), q.to_string()]);
                if !o.webp_preset.is_empty() && o.webp_preset != "none" && o.webp_preset != "default" {
                    args.extend(["-preset".into(), o.webp_preset.clone()]);
                }
            }
            if o.anim_loop != -1 && o.is_animation() {
                args.extend(["-loop".into(), o.anim_loop.max(0).to_string()]);
            }
        }
        "tiff" => {
            args.extend(["-c:v".into(), "tiff".into()]);
            let comp = if o.lossless { "raw".to_string() } else if o.tiff_compression.is_empty() { "lzw".into() } else { o.tiff_compression.clone() };
            args.extend(["-compression_algo".into(), comp]);
            if o.tiff_dpi > 0 { args.extend(["-dpi".into(), o.tiff_dpi.to_string()]); }
        }
        "avif" => build_avif_options(ctx, args, q),
        "jxl" => {
            args.extend(["-c:v".into(), if o.is_animation() { "libjxl_anim" } else { "libjxl" }.into()]);
            let d = if o.lossless { 0.0 } else { map_jxl_distance(q) };
            args.extend(["-distance".into(), format!("{d:.1}")]);
            args.extend(["-effort".into(), o.jxl_effort.clamp(1, 9).to_string()]);
            if o.jxl_modular { args.extend(["-modular".into(), "1".into()]); }
        }
        "gif" => {
            args.extend(["-c:v".into(), "gif".into()]);
            if o.anim_loop != -1 { args.extend(["-loop".into(), o.anim_loop.to_string()]); }
        }
        "bmp" => {
            args.extend(["-c:v".into(), "bmp".into()]);
        }
        "webm" => {
            args.extend(["-c:v".into(), "libvpx-vp9".into(), "-b:v".into(), "0".into()]);
            let crf = if o.lossless { 0 } else { ((100 - q) as f64 * 63.0 / 100.0).round() as i32 };
            args.extend(["-crf".into(), crf.to_string()]);
            args.extend(["-deadline".into(), "good".into(), "-cpu-used".into(), "2".into(), "-row-mt".into(), "1".into()]);
            args.extend(["-auto-alt-ref".into(), "1".into(), "-an".into()]);
        }
        _ => {}
    }
    if fmt != "gif" {
        if let Some(pix) = pix_fmt { args.extend(["-pix_fmt".into(), pix.to_string()]); }
    }
    let threads = if o.single_thread { 1 } else if o.auto_threads { auto_threads(ctx.settings.concurrency) } else { o.threads.max(1) };
    if threads > 0 { args.extend(["-threads".into(), threads.to_string()]); }
}

fn auto_threads(concurrency: u32) -> u32 {
    let total = thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(4);
    (total / concurrency.max(1)).max(1)
}

fn build_avif_options(ctx: &mut Ctx, args: &mut Vec<String>, q: i32) {
    let o = ctx.options;
    let enc = if o.encoder.is_empty() { "libaom-av1" } else { o.encoder.as_str() };
    let crf = if o.lossless { 0 } else { ((100 - q) as f64 * 63.0 / 100.0).round() as i32 };
    let e = enc.to_lowercase();
    args.extend(["-c:v".into(), enc.to_string()]);
    if e.contains("nvenc") {
        args.extend(["-cq".into(), crf.clamp(1, 63).to_string()]);
        let preset = normalize_hw_preset(&o.avif_hw_preset, "nvenc");
        args.extend(["-preset".into(), preset]);
        args.extend(["-spatial-aq".into(), if o.avif_nvenc_spatial_aq { "1" } else { "0" }.into()]);
        args.extend(["-aq-strength".into(), o.avif_nvenc_aq.clamp(1, 15).to_string()]);
    } else if e.contains("qsv") {
        args.extend(["-global_quality".into(), crf.clamp(1, 51).to_string()]);
        args.extend(["-preset".into(), normalize_hw_preset(&o.avif_hw_preset, "qsv")]);
        if o.avif_low_power { args.extend(["-low_power".into(), "1".into()]); }
    } else if e.contains("amf") {
        let qp = if crf >= 63 { 255 } else if crf == 62 { 249 } else { (crf * 4).max(1) };
        args.extend(["-rc".into(), "cqp".into(), "-qp_i".into(), qp.to_string(), "-qp_p".into(), qp.to_string()]);
        args.extend(["-quality".into(), normalize_hw_preset(&o.avif_hw_preset, "amf")]);
    } else if e.contains("vaapi") {
        args.extend(["-global_quality".into(), crf.clamp(1, 63).to_string()]);
    } else {
        args.extend(["-crf".into(), crf.to_string()]);
    }
    if e.contains("svt") {
        args.extend(["-preset".into(), o.avif_svt_preset.clamp(0, 13).to_string()]);
        let mut params = vec![];
        let tune = o.avif_svt_tune.to_lowercase();
        let tune_v = if tune.contains("vmaf") { Some("5") } else if tune.contains("ms_ssim") { Some("4") } else if tune.contains("ssim") { Some("2") } else if tune.contains("psnr") { Some("1") } else { None };
        if let Some(t) = tune_v { params.push(format!("tune={t}")); }
        if o.lossless { params.push("lossless=1".into()); }
        if !params.is_empty() { args.extend(["-svtav1-params".into(), params.join(":")]); }
        if o.chroma != "auto" && o.chroma != "4:2:0" {
            push_warn(ctx, "libsvtav1 仅支持 4:2:0，已忽略 4:4:4 / 4:2:2 色度子采样选择");
        }
    } else if e.contains("libaom") || e.is_empty() {
        args.extend(["-cpu-used".into(), o.avif_cpu_used.min(8).to_string()]);
        if o.avif_still { args.extend(["-still-picture".into(), "1".into()]); }
        if o.avif_row_mt { args.extend(["-row-mt".into(), "1".into()]); }
        if o.avif_aq_mode == "variance" || o.avif_aq_mode == "complexity" {
            args.extend(["-aq-mode".into(), o.avif_aq_mode.clone()]);
        }
        args.extend(["-enable-cdef".into(), if o.avif_cdef { "1" } else { "0" }.into()]);
        args.extend(["-enable-intrabc".into(), if o.avif_intrabc { "1" } else { "0" }.into()]);
        if o.avif_denoise > 0 { args.extend(["-denoise-noise-level".into(), o.avif_denoise.min(50).to_string()]); }
        let tune = o.avif_tune.to_lowercase();
        if tune.contains("iq") {
            args.extend(["-usage".into(), "allintra".into(), "-aom-params".into(), "tune=iq".into()]);
        } else if tune.contains("psnr") {
            args.extend(["-tune".into(), "psnr".into()]);
        } else if tune.contains("ssim") {
            args.extend(["-tune".into(), "ssim".into()]);
        }
    }
}

fn normalize_hw_preset(value: &str, family: &str) -> String {
    let v = value.trim().to_lowercase();
    match family {
        "nvenc" => {
            if let Some(rest) = v.strip_prefix('p') { if matches!(rest, "1" | "2" | "3" | "4" | "5" | "6" | "7") { return format!("p{rest}"); } }
            match v.as_str() { "high_quality" | "quality" => "p7".into(), "fast" | "speed" => "p1".into(), "balanced" => "p4".into(), _ => "p4".into() }
        }
        "qsv" => match v.as_str() {
            "veryfast" | "faster" | "fast" | "medium" | "slow" | "slower" | "veryslow" => v,
            _ => "medium".into(),
        },
        "amf" => match v.as_str() {
            "high_quality" | "quality" | "balanced" | "speed" => v,
            _ => "balanced".into(),
        },
        _ => v,
    }
}

fn post_steps(ctx: &mut Ctx, _fmt: &str) {
    let o = ctx.options;
    let Some(exiftool) = ctx.settings.tool("exiftool") else {
        let any = o.metadata_mode == "StripAll" || o.strip_gps || o.strip_time || o.strip_camera || o.strip_all_exif || o.strip_xmp || o.thumbnail;
        if any { push_warn(ctx, "未找到 exiftool：元数据剥离 / 缩略图嵌入未执行"); }
        return;
    };
    if o.thumbnail {
        let thumb = ctx.task_dir.join("thumb.jpg");
        if let Some(ff) = ctx.settings.tool("ffmpeg") {
            let (tw, th) = thumbnail_size(ctx.probe.width, ctx.probe.height, o.thumbnail_size);
            let targs: Vec<String> = vec![
                "-hide_banner".into(), "-y".into(), "-v".into(), "error".into(), "-nostats".into(),
                "-i".into(), ctx.temp_output.to_string_lossy().to_string(),
                "-vf".into(), format!("scale={tw}:{th}:flags=lanczos"), "-frames:v".into(), "1".into(),
                "-q:v".into(), "5".into(), thumb.to_string_lossy().to_string(),
            ];
            ctx.steps.push(Step { program: ff, args: targs, progress: false, label: "thumbnail-generate" });
        }
    }
    let mut a = vec!["-overwrite_original".to_string()];
    a.extend(strip_args(o));
    if a.len() > 1 || o.thumbnail {
        if o.thumbnail {
            let thumb = ctx.task_dir.join("thumb.jpg");
            a.push(format!("-ThumbnailImage<={}", thumb.display()));
        }
        a.push(ctx.temp_output.to_string_lossy().to_string());
        ctx.steps.push(Step { program: exiftool.clone(), args: a, progress: false, label: "metadata" });
    }
}

fn thumbnail_size(w: u32, h: u32, long_edge: u32) -> (u32, u32) {
    let le = long_edge.max(16);
    if w >= h {
        let tw = le.min(w.max(1));
        (tw, ((h as f64 * tw as f64 / w.max(1) as f64).round() as u32).max(1))
    } else {
        let th = le.min(h.max(1));
        (((w as f64 * th as f64 / h.max(1) as f64).round() as u32).max(1), th)
    }
}

fn strip_args(o: &Options) -> Vec<String> {
    let mut a = vec![];
    if o.metadata_mode == "StripAll" {
        a.push("-all=".into());
        return a;
    }
    if o.strip_all_exif { a.extend(["-EXIF:all=".into(), "-IFD0:all=".into(), "-ExifIFD:all=".into(), "-GPS:all=".into(), "-InteropIFD:all=".into()]); }
    if o.strip_xmp { a.push("-XMP:all=".into()); }
    if o.strip_gps { a.extend(["-GPS:all=".into(), "-XMP:Geotag=".into(), "-XMP:GPSLatitude=".into(), "-XMP:GPSLongitude=".into(), "-XMP:GPSAltitude=".into()]); }
    if o.strip_time { a.extend(["-alldates=".into(), "-TimeZoneOffset=".into(), "-XMP:DateTimeOriginal=".into(), "-XMP:CreateDate=".into(), "-XMP:ModifyDate=".into()]); }
    if o.strip_camera {
        for tag in ["Make", "Model", "LensModel", "LensMake", "LensInfo", "FNumber", "ExposureTime", "ISO", "FocalLength", "FocalLengthIn35mmFormat", "ExposureProgram", "ExposureCompensation", "ApertureValue", "ShutterSpeedValue", "MaxApertureValue", "Flash", "WhiteBalance", "MeteringMode", "SerialNumber", "InternalSerialNumber", "ImageUniqueID", "OwnerName"] {
            a.push(format!("-{tag}="));
        }
    }
    a
}

/// Assemble every external step for one file.
pub fn build_plan(
    settings: &Settings,
    input: &Path,
    working_input: &Path,
    final_output: &Path,
    temp_output: &Path,
    o: &Options,
    probe: &ProbeInfo,
    task_dir: &Path,
    preview_only: bool,
) -> Result<Plan, String> {
    let fmt = o.format.as_str();
    let backend = o.effective_backend();
    let mut ctx = Ctx {
        settings, input, working_input: working_input.to_path_buf(), final_output, temp_output: temp_output.to_path_buf(),
        options: o, probe, task_dir, preview_only,
        warnings: vec![], steps: vec![],
    };
    let ffmpeg = settings.ffmpeg();

    if backend == "EntropyOnly" {
        let jpegtran = tool_or_err(settings, "jpegtran", "仅熵编码优化需要 jpegtran")?;
        let mut args = vec!["-copy".to_string(), "all".to_string(), "-optimize".to_string(), "-outfile".to_string(), temp_output.to_string_lossy().to_string(), working_input.to_string_lossy().to_string()];
        if o.jpeg_entropy_level == "Aggressive" {
            push_warn(&mut ctx, "激进档已执行 jpegtran Huffman 优化 + 结构清理；EXIF 缩略图与 ICC 重写未执行");
        }
        if o.jpeg_entropy_gainmap { push_warn(&mut ctx, "GainMap / MPF 容器重写未在此构建中执行，按普通 JPEG 处理"); }
        let _ = &mut args;
        ctx.steps.push(Step { program: jpegtran, args, progress: false, label: "jpegtran" });
    } else {
        // ── RAW pre-processing / DNG output ──
        let mut encode_input = ctx.working_input.clone();
        if o.is_raw() || fmt == "dng" {
            let dngtool = settings.tool("dngtool");
            if fmt == "dng" {
                let tool = dngtool.ok_or_else(|| "输出 DNG 需要 dngtool（LibRaw + Adobe DNG SDK）。请在设置中指定 dngtool 路径".to_string())?;
                let mut a = vec!["-e".to_string(), "-i".into(), ctx.input.to_string_lossy().to_string(), "-O".into(), final_output.to_string_lossy().to_string()];
                if o.dng_compression == 1 {
                    a.extend(["-jxl".into(), "-jxlq".into(), o.dng_jxl_quality.to_string(), "-effort".into(), o.dng_jxl_effort.clamp(1, 9).to_string(), "-decode_speed".into(), o.dng_jxl_decode_speed.clamp(1, 4).to_string()]);
                } else {
                    a.push("-lossless".into());
                }
                if o.dng_linear { a.push("-linear".into()); }
                if o.dng_bit_depth <= 8 { a.push("-4".into()); }
                if o.dng_highlight != 1 { a.extend(["-H".into(), o.dng_highlight.to_string()]); }
                if o.dng_lens { a.push("-lens-corr".into()); }
                let threads = if o.auto_threads { 0 } else { o.threads };
                if threads > 0 { a.extend(["-threads".into(), threads.to_string()]); }
                if o.metadata_mode == "StripAll" || o.strip_all_exif || o.strip_xmp { a.push("-no-raw-meta".into()); }
                if o.strip_gps || o.metadata_mode == "StripAll" { a.push("-no-gps".into()); }
                ctx.steps.push(Step { program: tool, args: a, progress: false, label: "dngtool" });
                return Ok(Plan { steps: ctx.steps, preview: String::new(), warnings: ctx.warnings, temp_output: None, final_output: Some(final_output.to_path_buf()), post_notes: vec![] });
            }
            if let Some(tool) = dngtool {
                let decoded = task_dir.join("raw-decoded.tiff");
                let is_dng = input.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("dng"));
                let mut a = if is_dng {
                    let space = match o.raw_color_target.as_str() { "rec709" => "srgb", "auto" => "auto", _ => "rec2020" };
                    vec!["-rdp".into(), "-rdspace".into(), space.into(), "-i".into(), input.to_string_lossy().to_string(), "-O".into(), decoded.to_string_lossy().to_string()]
                } else {
                    let mut a = vec!["-d".into(), "-T".into(), "-o".into(), "0".into(), "-q".into(), "3".into(), "-W".into(), "-H".into(), o.dng_highlight.min(2).to_string(), "-6".into(), "-i".into(), input.to_string_lossy().to_string(), "-O".into(), decoded.to_string_lossy().to_string()];
                    if !o.auto_threads && o.threads > 0 { a.extend(["-threads".into(), o.threads.to_string()]); }
                    a
                };
                if is_dng && o.raw_color_target == "auto" { a[3] = "rec2020".into(); }
                ctx.steps.push(Step { program: tool, args: a, progress: false, label: "raw decode" });
                encode_input = decoded;
            } else {
                push_warn(&mut ctx, "未找到 dngtool：尝试交由 ffmpeg 直接解码 RAW（可能失败）");
            }
        }

        // ── external JPEG encoders ──
        if fmt == "jpg" && o.jpeg_encoder == "Cjpegli" {
            let cjpegli = tool_or_err(settings, "cjpegli", "JPEG LI 编码需要 cjpegli")?;
            let mut a = vec![
                encode_input.to_string_lossy().to_string(), temp_output.to_string_lossy().to_string(),
                "--distance".into(), format!("{:.1}", map_jpegli_distance(o.quality)),
            ];
            if o.cjpegli_chroma != "auto" && !o.cjpegli_chroma.is_empty() {
                a.extend(["--chroma_subsampling".into(), o.cjpegli_chroma.clone()]);
            }
            if o.cjpegli_progressive >= 0 { a.extend(["-p".into(), o.cjpegli_progressive.to_string()]); }
            if !o.cjpegli_optimize {
                a.push("--fixed_code".into());
                if o.cjpegli_progressive != 0 { push_warn(&mut ctx, "关闭 Huffman 优化时 cjpegli 强制使用 -p 0（基线）"); }
            }
            if !o.cjpegli_adaptive_quant { a.push("--noadaptive_quantization".into()); }
            if o.cjpegli_backend == "sjpeg" {
                a.extend(["--jpeg_encoder".into(), "sjpeg".into()]);
                if o.cjpegli_psnr > 0.0 { a.extend(["--psnr".into(), format!("{:.1}", o.cjpegli_psnr)]); }
            }
            if o.color_out_matrix == "xyb" { a.push("--xyb".into()); }
            ctx.steps.push(Step { program: cjpegli, args: a, progress: false, label: "cjpegli" });
        } else if fmt == "jxl" && o.jxl_encoder_cjxl {
            let cjxl = tool_or_err(settings, "cjxl", "JPEG XL 外部编码需要 cjxl")?;
            let is_jpeg = input.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_lowercase().as_str(), "jpg" | "jpeg" | "jpe" | "jfif"));
            let rewrap = o.jxl_lossless_jpeg && is_jpeg && o.metadata_mode == "PreserveAll" && !o.strip_gps && !o.strip_all_exif && !o.strip_xmp && !o.strip_camera && !o.strip_time;
            let mut a = vec![encode_input.to_string_lossy().to_string(), temp_output.to_string_lossy().to_string(), "-e".into(), o.cjxl_effort.clamp(1, 9).to_string()];
            if rewrap {
                a.extend(["-d".into(), "0".into(), "--lossless_jpeg=1".into()]);
            } else if o.lossless {
                a.extend(["-d".into(), "0".into(), "--lossless_jpeg=0".into()]);
            } else {
                a.extend(["-d".into(), format!("{:.1}", map_jxl_distance(o.quality)), "--lossless_jpeg=0".into()]);
            }
            if o.jxl_lossless_jpeg && is_jpeg && !rewrap { push_warn(&mut ctx, "已请求元数据剥离：为兑现剥离放弃 JPEG 无损重封装，改为按像素重编码"); }
            if o.jxl_modular { a.push("--modular=1".into()); }
            if o.cjxl_progressive { a.push("--progressive".into()); }
            let noise = cjxl_noise(o.cjxl_auto_photon, o.cjxl_photon_iso, input);
            if let Some(n) = noise { a.push(format!("--photon_noise_iso={n}")); }
            ctx.steps.push(Step { program: cjxl, args: a, progress: false, label: "cjxl" });
        } else if fmt == "jxr" {
            // Encode an intermediate 16-bit TIFF and let JxrEncApp produce the .jxr file.
            let target = task_dir.join("jxr-input.bmp");
            let mut a: Vec<String> = vec!["-y".into(), "-hide_banner".into(), "-v".into(), "warning".into(), "-i".into(), encode_input.to_string_lossy().to_string()];
            let mut vf: Vec<String> = vec![];
            if let Some(f) = video_filters(&mut ctx) { vf.push(f); }
            if !vf.is_empty() { a.extend(["-vf".into(), vf.join(",")]); }
            a.extend(["-frames:v".into(), "1".into(), "-update".into(), "1".into(), "-c:v".into(), "bmp".into(), "-pix_fmt".into(), "bgr24".into(), target.to_string_lossy().to_string()]);
            ctx.steps.push(Step { program: ffmpeg.clone(), args: a, progress: false, label: "jxr prepare" });
            if let Some(jxr) = settings.tool("JxrEncApp") {
                let q = if o.lossless { 1.0 } else { o.quality.clamp(0, 100) as f64 / 100.0 };
                let mut a = vec!["-i".into(), target.to_string_lossy().to_string(), "-o".into(), temp_output.to_string_lossy().to_string(), "-q".into(), format!("{q:.2}")];
                if o.chroma != "auto" {
                    let d = if o.chroma.contains("444") { 3 } else if o.chroma.contains("422") { 2 } else { 1 };
                    a.extend(["-d".into(), d.to_string()]);
                }
                ctx.steps.push(Step { program: jxr, args: a, progress: false, label: "JxrEncApp" });
            } else {
                push_warn(&mut ctx, "未找到 JxrEncApp：回退 FFmpeg libjxr（不保证质量参数生效）");
                let mut a: Vec<String> = vec!["-y".into(), "-hide_banner".into(), "-i".into(), encode_input.to_string_lossy().to_string()];
                let mut vf: Vec<String> = vec![];
                if let Some(f) = video_filters(&mut ctx) { vf.push(f); }
                if !vf.is_empty() { a.extend(["-vf".into(), vf.join(",")]); }
                a.extend(["-frames:v".into(), "1".into(), "-c:v".into(), "libjxr".into(), "-pix_fmt".into()]);
                let pix = match o.chroma.as_str() { "4:2:0" => "yuv420p", "4:2:2" => "yuv422p", _ => "gbrp" };
                a.push(pix.into());
                a.push(temp_output.to_string_lossy().to_string());
                ctx.steps.push(Step { program: ffmpeg.clone(), args: a, progress: false, label: "libjxr" });
            }
        } else {
            // ── FFmpeg encode ──
            let mut a: Vec<String> = vec!["-y".into()];
            if o.mode == "animation" && o.anim_duration.filter(|d| *d > 0.0).is_some() {
                // -t is placed before -i so decoding can stop early, but keep it as output option below for accuracy.
            }
            a.extend(input_color_args(&ctx));
            a.extend(["-i".into(), encode_input.to_string_lossy().to_string()]);
            if !ctx.steps.is_empty() {
                // RAW pre-processing may have produced an untagged 16-bit TIFF; it is linear.
                if o.raw_color_target != "rec709" && !o.use_advanced_color {
                    // metadata from the intermediate is trusted
                }
            }
            if let Some(f) = video_filters(&mut ctx) { a.extend(["-vf".into(), f]); }
            let bd = resolve_bit_depth(&ctx);
            let pix = ffmpeg_pix_fmt(&mut ctx, fmt, bd);
            if matches!(fmt, "jpg" | "jxl" | "webp" | "avif") {
                if o.lossless && fmt == "webp" { /* handled in options */ }
                if o.lossless && fmt == "avif" && o.encoder.contains("nvenc") {
                    push_warn(&mut ctx, "AV1 NVENC 不支持无损，已落到 -cq 1（仍有损）");
                }
            }
            if fmt == "jpg" && o.lossless { push_warn(&mut ctx, "FFmpeg mjpeg 为有损编码：JPEG 的「无损」勾选不会生效；无损 JPEG 请使用 DNG 压缩或 JPEG XL"); }
            encoder_options(&mut ctx, &mut a, fmt, pix.as_deref());
            if fmt == "webm" {
                let dur = o.anim_duration.map(|d| d.min(3.0)).unwrap_or(3.0);
                a.extend(["-t".into(), format!("{dur:.3}")]);
            } else if o.mode == "animation" {
                if let Some(d) = o.anim_duration.filter(|d| *d > 0.0) { a.extend(["-t".into(), format!("{d:.3}")]); }
            }
            if o.use_advanced_color {
                if o.color_primaries != "auto" { a.extend(["-color_primaries".into(), o.color_primaries.clone()]); }
                if o.color_trc != "auto" { a.extend(["-color_trc".into(), o.color_trc.clone()]); }
                if o.color_matrix != "auto" && !matches!(fmt, "jpg" | "png" | "apng" | "jxl") { a.extend(["-colorspace".into(), o.color_matrix.clone()]); }
                if o.color_out_matrix != "auto" && o.color_out_matrix != "rgb" && !matches!(fmt, "jpg" | "png" | "apng" | "jxl") {
                    let m = if o.color_out_matrix == "bt601" { "smpte170m" } else { &o.color_out_matrix };
                    a.extend(["-colorspace".into(), m.to_string()]);
                }
                if o.color_range == "tv" || o.color_range == "pc" {
                    a.extend(["-color_range".into(), o.color_range.clone()]);
                }
            }
            if o.metadata_mode == "StripAll" { a.push("-map_metadata".into()); a.push("-1".into()); }
            if !o.is_animation() {
                a.extend(["-frames:v".into(), "1".into()]);
                if !matches!(fmt, "gif" | "apng" | "webm") {
                    a.extend(["-update".into(), "1".into()]);
                }
            }
            if !matches!(fmt, "jpg" | "png" | "apng" | "webp" | "tiff" | "avif" | "jxl" | "gif" | "webm" | "jxr") {
                a.extend(["-f".into(), encode_ext(fmt).into()]);
            }
            a.push(temp_output.to_string_lossy().to_string());
            ffmpeg_step(&mut ctx, &ffmpeg, a, "ffmpeg");
        }
    }

    // ── PNG optimizer post-process ──
    if fmt == "png" && o.png_optimizer != "off" && backend != "EntropyOnly" {
        if let Some(oxipng) = settings.tool("oxipng") {
            let opt_out = task_dir.join("optimized.png");
            let mut a = vec!["-o".to_string(), match o.png_optimizer.as_str() { "default" => "2", "max" => "4", "zopfli15" | "zopfli30" => "4", _ => "2" }.into()];
            match o.png_optimizer.as_str() {
                "zopfli15" => a.extend(["--zopfli".into(), "15".into()]),
                "zopfli30" => a.extend(["--zopfli".into(), "30".into()]),
                _ => {}
            }
            a.extend(["--out".into(), opt_out.to_string_lossy().to_string(), temp_output.to_string_lossy().to_string()]);
            // Mark step; runner swaps output into temp_output after success.
            ctx.steps.push(Step { program: oxipng, args: a, progress: false, label: "oxipng" });
        } else {
            push_warn(&mut ctx, format!("未找到 oxipng：PNG 优化档位 {} 未执行", o.png_optimizer));
        }
    }

    post_steps(&mut ctx, fmt);

    let preview = ctx.steps.iter().map(|s| display_cmd(&s.program, &s.args)).collect::<Vec<_>>().join("\n");
    Ok(Plan {
        steps: ctx.steps,
        preview,
        warnings: ctx.warnings,
        temp_output: if o.format == "dng" { None } else { Some(temp_output.to_path_buf()) },
        final_output: Some(final_output.to_path_buf()),
        post_notes: vec![],
    })
}

fn cjxl_noise(auto: bool, iso: u32, input: &Path) -> Option<String> {
    if auto {
        // Only a lightweight EXIF ISO read; failure simply leaves photon noise off.
        let data = fs::read(input).ok()?;
        let txt = String::from_utf8_lossy(&data);
        // EXIF ISO tag 0x8827 is binary; avoid guessing. Return None unless a tag was configured.
        let _ = txt;
        None
    } else if iso > 0 {
        Some(iso.to_string())
    } else {
        None
    }
}

/// Single-file preview for the UI. Uses the final output path as a placeholder;
/// temp names differ only during execution.
pub fn preview(settings: &Settings, input: &Path, output: &Path, o: &Options) -> Result<(String, ProbeInfo, Vec<String>), String> {
    let probe = probe(settings, input)?;
    if crate::native::available() && !crate::native::disable_via_env() {
        let replace = o.format == "jpg" && o.jpeg_encoder == "EntropyOnly" && o.jpeg_replace_source;
        if let Some(Ok(cmd)) = crate::native::preview(settings, input, output, None, o, replace) {
            return Ok((cmd, probe, vec![]));
        }
    }
    if o.gainmap_enable {
        if o.format != "jpg" {
            return Err("单图 GainMap 输出在本构建仅接入 JPEG Ultra HDR；AVIF / JXL 的 GainMap 写出尚未接入".into());
        }
        let tm = match probe.color_transfer.as_str() {
            "smpte2084" | "arib-std-b67" => "HDR 检测通过：FFmpeg 生成 SDR 底图 → GPUI 内置 Ultra HDR 合成（ISO/XMP + MPF）",
            _ => "源文件不是 HDR（PQ / HLG）；GainMap 需要 HDR 输入",
        };
        return Ok((format!("Ultra HDR JPEG：{tm}\n输出 → {}", output.display()), probe, vec![]));
    }
    let task_dir = settings.cache_root().join("preview");
    let tmp = output.with_file_name(format!(".preview.{}", output.file_name().unwrap_or_default().to_string_lossy()));
    let mut plan = build_plan(settings, input, input, output, &tmp, o, &probe, &task_dir, true)?;
    // Hide the internal temp path from user-facing previews.
    let final_s = output.to_string_lossy().to_string();
    let tmp_s = tmp.to_string_lossy().to_string();
    plan.preview = plan.preview.replace(&quote_arg(&tmp_s), &quote_arg(&final_s)).replace(&tmp_s, &final_s);
    plan.warnings.extend(plan.post_notes.clone());
    Ok((plan.preview, probe, plan.warnings))
}

struct StepResult {
    code: i32,
    cancelled: bool,
}

fn run_step(step: &Step, cancel: &AtomicBool, tx: &mpsc::Sender<JobEvent>, duration: f64, out_time: &mut f64, log: &mut VecDeque<String>) -> StepResult {
    let _ = tx.send(JobEvent::Log(format!("$ {}", display_cmd(&step.program, &step.args))));
    let mut cmd = Command::new(&step.program);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if step.progress {
        cmd.args(["-progress", "pipe:1", "-nostats"]);
    }
    cmd.args(&step.args);
    #[cfg(windows)]
    {
        let mut flags = 0x0800_0000u32; // CREATE_NO_WINDOW
        flags |= match EXECUTION_PRIORITY.load(Ordering::Relaxed) {
            0 => 0x0000_0040, // IDLE_PRIORITY_CLASS
            1 => 0x0000_4000, // BELOW_NORMAL_PRIORITY_CLASS
            3 => 0x0000_8000, // ABOVE_NORMAL_PRIORITY_CLASS
            4 => 0x0000_0080, // HIGH_PRIORITY_CLASS
            _ => 0,
        };
        cmd.creation_flags(flags);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(JobEvent::Log(format!("启动失败：{}：{e}", step.program.display())));
            return StepResult { code: -1, cancelled: false };
        }
    };
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (line_tx, line_rx) = mpsc::channel::<(bool, String)>();
    let out_handle = stdout.map(|s| {
        let tx = line_tx.clone();
        thread::spawn(move || {
            for line in BufReader::new(s).lines().map_while(Result::ok) { let _ = tx.send((true, line)); }
        })
    });
    let err_handle = stderr.map(|s| {
        let tx = line_tx.clone();
        thread::spawn(move || {
            for line in BufReader::new(s).lines().map_while(Result::ok) { let _ = tx.send((false, line)); }
        })
    });
    drop(line_tx);
    let mut cancelled = false;
    let mut speed = String::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            let _ = child.kill();
            break;
        }
        match line_rx.recv_timeout(Duration::from_millis(60)) {
            Ok((is_out, line)) => {
                if is_out && step.progress {
                    if let Some(v) = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms=")) {
                        if let Ok(us) = v.trim().parse::<f64>() {
                            *out_time = us / 1_000_000.0;
                        }
                    } else if let Some(v) = line.strip_prefix("speed=") {
                        speed = v.trim().to_string();
                    } else if line.starts_with("progress=") {
                        let pct = if duration > 0.0 { Some(((*out_time / duration) as f32 * 100.0).clamp(0.0, 100.0)) } else { None };
                        let _ = tx.send(JobEvent::Progress { percent: pct, out_time: *out_time, speed: speed.clone(), duration });
                    }
                } else if !line.trim().is_empty() && !line.starts_with("frame=") && !line.starts_with("bitrate=") {
                    log.push_back(line.clone());
                    while log.len() > 4000 { log.pop_front(); }
                    let _ = tx.send(JobEvent::Log(line));
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Ok(Some(status)) = child.try_wait() {
                    // Drain any remaining lines already queued.
                    thread::sleep(Duration::from_millis(30));
                    while let Ok((is_out, line)) = line_rx.try_recv() {
                        if !(is_out && step.progress) && !line.trim().is_empty() && !line.starts_with("frame=") && !line.starts_with("bitrate=") {
                            log.push_back(line.clone());
                            while log.len() > 4000 { log.pop_front(); }
                            let _ = tx.send(JobEvent::Log(line));
                        }
                    }
                    if let Some(h) = out_handle { let _ = h.join(); }
                    if let Some(h) = err_handle { let _ = h.join(); }
                    return StepResult { code: status.code().unwrap_or(-1), cancelled };
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = child.wait();
    if let Some(h) = out_handle { let _ = h.join(); }
    if let Some(h) = err_handle { let _ = h.join(); }
    StepResult { code: status.ok().and_then(|s| s.code()).unwrap_or(-1), cancelled }
}

/// Clean an aggressive entropy-only JPEG: remove duplicate APP/COM segments,
/// marker fill bytes, and bytes trailing EOI. DCT/quantisation are untouched.
fn aggressive_jpeg_clean(path: &Path) -> Result<(), String> {
    let data = fs::read(path).map_err(|e| e.to_string())?;
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 { return Err("不是有效 JPEG".into()); }
    let mut out: Vec<u8> = Vec::with_capacity(data.len());
    out.extend_from_slice(&data[..2]);
    let mut i = 2;
    let mut seen: std::collections::HashSet<Vec<u8>> = Default::default();
    while i + 1 < data.len() {
        if data[i] != 0xFF {
            // entropy-coded data or unexpected byte: copy verbatim from here
            out.extend_from_slice(&data[i..]);
            break;
        }
        let mut j = i + 1;
        while j < data.len() && data[j] == 0xFF { j += 1; }
        if j >= data.len() { break; }
        let marker = data[j];
        i = j + 1;
        if marker == 0xD9 { out.extend_from_slice(&[0xFF, 0xD9]); break; }
        if marker == 0x01 || (0xD0..=0xD7).contains(&marker) { out.extend_from_slice(&[0xFF, marker]); continue; }
        if i + 2 > data.len() { break; }
        let len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
        if len < 2 || i + len > data.len() { return Err("JPEG 段长度损坏".into()); }
        let seg = &data[i..i + len];
        if marker == 0xDA {
            // Start of scan: copy the rest and stop structural scanning.
            out.extend_from_slice(&[0xFF, marker]);
            out.extend_from_slice(seg);
            i += len;
            out.extend_from_slice(&data[i..]);
            break;
        }
        let is_app_or_com = marker == 0xFE || (0xE0..=0xEF).contains(&marker);
        let key = vec![marker];
        let keep = if is_app_or_com {
            let mut k = key.clone(); k.extend_from_slice(seg);
            seen.insert(k)
        } else { true };
        if keep { out.extend_from_slice(&[0xFF, marker]); out.extend_from_slice(seg); }
        i += len;
    }
    // Drop trailing bytes after the final EOI marker.
    if let Some(pos) = out.windows(2).rposition(|w| w == [0xFF, 0xD9]) {
        if pos + 2 < out.len() { out.truncate(pos + 2); }
    }
    fs::write(path, out).map_err(|e| e.to_string())
}

pub fn execute(
    settings: &Settings,
    input: &Path,
    output: &Path,
    o: &Options,
    task_root: &Path,
    cancel: Arc<AtomicBool>,
    tx: mpsc::Sender<JobEvent>,
) -> Result<(), String> {
    let task_dir = task_root.join(format!("job-{}-{}", std::process::id(), unique_id()));
    fs::create_dir_all(&task_dir).map_err(|e| format!("无法创建临时目录：{e}"))?;
    let result = execute_inner(settings, input, output, o, &task_dir, &cancel, &tx);
    let _ = fs::remove_dir_all(&task_dir);
    result
}

fn execute_inner(
    settings: &Settings,
    input: &Path,
    output: &Path,
    o: &Options,
    task_dir: &Path,
    cancel: &AtomicBool,
    tx: &mpsc::Sender<JobEvent>,
) -> Result<(), String> {
    let replaces_source = o.format == "jpg" && o.jpeg_encoder == "EntropyOnly" && o.jpeg_replace_source;
    if output.exists() && !o.allow_overwrite && !replaces_source {
        return Err(format!("输出文件已存在，已按「不覆盖已有文件」设置跳过：{}", output.display()));
    }
    let probe = probe(settings, input)?;
    let _ = tx.send(JobEvent::Info(probe.clone()));
    if o.gainmap_enable {
        return execute_single_gainmap(settings, input, output, o, &probe, task_dir, cancel, tx);
    }
    let mut log: VecDeque<String> = VecDeque::new();
    let ext = encode_ext(&o.format);
    let temp_name = format!(".{}.{}.tmp.{}", output.file_stem().unwrap_or_default().to_string_lossy(), std::process::id(), ext);
    let temp_output = output.parent().unwrap_or_else(|| Path::new(".")).join(temp_name);
    let plan = build_plan(settings, input, input, output, &temp_output, o, &probe, task_dir, false)?;
    for w in &plan.warnings {
        let _ = tx.send(JobEvent::Log(format!("⚠ {w}")));
    }
    let _ = fs::create_dir_all(output.parent().unwrap_or_else(|| Path::new(".")));

    let mut out_time = 0.0;
    let mut steps = plan.steps.clone();
    let mut extra_steps: Vec<Step> = vec![];
    for step in &steps {
        if step.label == "ffmpeg" && step.progress {
            let _ = tx.send(JobEvent::Progress { percent: Some(0.0), out_time: 0.0, speed: String::new(), duration: probe.duration });
        }
    }
    // Execute main steps, remembering oxipng output to swap in afterwards.
    let total = steps.len();
    let mut idx = 0;
    while idx < steps.len() {
        let step = steps[idx].clone();
        if cancel.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&temp_output);
            return Err("已取消".into());
        }
        if step.label == "oxipng" {
            let res = run_step(&step, cancel, tx, probe.duration, &mut out_time, &mut log);
            if res.cancelled { return Err("已取消".into()); }
            if res.code != 0 { return Err(format!("oxipng 失败（退出码 {}）", res.code)); }
            // args: ... --out <opt_out> <tmp>
            if let Some(pos) = step.args.iter().position(|a| a == "--out") {
                if let Some(opt_out) = step.args.get(pos + 1) {
                    fs::rename(opt_out, &temp_output).map_err(|e| format!("替换优化后的 PNG 失败：{e}"))?;
                }
            }
            idx += 1;
            continue;
        }
        let res = run_step(&step, cancel, tx, probe.duration, &mut out_time, &mut log);
        if res.cancelled { let _ = fs::remove_file(&temp_output); return Err("已取消".into()); }
        if res.code != 0 {
            let tail = log.iter().rev().take(6).cloned().collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
            let _ = fs::remove_file(&temp_output);
            return Err(format!("{} 失败（退出码 {}）{}", step.label, res.code, if tail.is_empty() { String::new() } else { format!("\n{tail}") }));
        }
        idx += 1;
    }
    let _ = (total, &mut extra_steps);

    if o.format == "jpg" && o.jpeg_encoder == "EntropyOnly" && o.jpeg_entropy_level == "Aggressive" {
        aggressive_jpeg_clean(&temp_output)?;
    }
    // WebM sticker size gate (256 KB): rerun the encode with a higher CRF until it fits.
    if o.format == "webm" {
        let limit = 256 * 1024u64;
        let enc_idx = plan.steps.iter().rposition(|s| s.label == "ffmpeg");
        if let Some(ei) = enc_idx {
            let mut crf_step = steps[ei].clone();
            for attempt in 0..7 {
                let size = fs::metadata(&temp_output).map(|m| m.len()).unwrap_or(0);
                if size <= limit || size == 0 { break; }
                if let Some(pos) = crf_step.args.iter().position(|a| a == "-crf") {
                    if let Some(val) = crf_step.args.get_mut(pos + 1) {
                        let cur: i32 = val.parse().unwrap_or(30);
                        let next = (cur + 6).min(63);
                        *val = next.to_string();
                        let _ = tx.send(JobEvent::Log(format!("[webm] 文件 {} B 超过 256 KB 上限，第 {} 次重试：CRF {}", size, attempt + 1, next)));
                        let res = run_step(&crf_step, cancel, tx, probe.duration, &mut out_time, &mut log);
                        if res.cancelled { let _ = fs::remove_file(&temp_output); return Err("已取消".into()); }
                        if res.code != 0 { let _ = fs::remove_file(&temp_output); return Err(format!("webm 体积重试失败（退出码 {}）", res.code)); }
                    }
                }
            }
            let size = fs::metadata(&temp_output).map(|m| m.len()).unwrap_or(0);
            if size > limit { let _ = fs::remove_file(&temp_output); return Err(format!("webm 无法压到 256 KB 以内（最后 {} B）", size)); }
        }
    }

    if cancel.load(Ordering::Relaxed) { let _ = fs::remove_file(&temp_output); return Err("已取消".into()); }
    let final_path = plan.final_output.clone().unwrap_or_else(|| output.to_path_buf());
    if let Some(tmp) = plan.temp_output.clone() {
        if !tmp.is_file() {
            let _ = fs::remove_file(&temp_output);
            return Err("编码步骤未生成输出文件".into());
        }
        if final_path != tmp {
            fs::rename(&tmp, &final_path).map_err(|e| format!("写入最终文件失败（{}）：{e}", final_path.display()))?;
        }
        let _ = fs::remove_file(&temp_output);
    }
    let _ = tx.send(JobEvent::Progress { percent: Some(100.0), out_time: probe.duration.max(out_time), speed: String::new(), duration: probe.duration });
    let _ = tx.send(JobEvent::Log(format!("✅ 完成：{}", final_path.display())));
    Ok(())
}

fn unique_id() -> u64 {
    static N: AtomicU64 = AtomicU64::new(0);
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    t ^ (N.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

fn execute_single_gainmap(
    settings: &Settings,
    input: &Path,
    output: &Path,
    o: &Options,
    probe: &ProbeInfo,
    task_dir: &Path,
    cancel: &AtomicBool,
    tx: &mpsc::Sender<JobEvent>,
) -> Result<(), String> {
    if o.format != "jpg" {
        return Err("单图 GainMap 输出在本构建仅接入 JPEG Ultra HDR；AVIF / JXL 的 GainMap 写出尚未接入".into());
    }
    let declared_trc = if o.use_advanced_color && matches!(o.color_trc.as_str(), "smpte2084" | "arib-std-b67") { Some(o.color_trc.clone()) } else { None };
    let effective_trc = if matches!(probe.color_transfer.as_str(), "smpte2084" | "arib-std-b67") { probe.color_transfer.clone() } else { declared_trc.clone().unwrap_or_default() };
    if effective_trc.is_empty() {
        return Err(format!(
            "GainMap 需要 HDR 源（PQ smpte2084 或 HLG arib-std-b67），当前源传递函数为「{}」。请先选择真正的 HDR 输入文件；SDR 源没有可记录的高光增益。",
            if probe.color_transfer.is_empty() { "unknown" } else { &probe.color_transfer }
        ));
    }
    let curve = match o.color_tone_map.as_str() { "hable" => "hable", "reinhard" => "reinhard", _ => "mobius" };
    let sdr_png = task_dir.join("sdr-base.png");
    let vf = format!(
        "zscale=tin={effective_trc}:t=linear:npl=100,format=gbrpf32le,tonemap=tonemap={curve}:desat=0,zscale=t=iec61966-2-1,format=rgb24"
    );
    let _ = tx.send(JobEvent::Log(format!("[gainmap] 生成 SDR 底图：FFmpeg tonemap={curve}（{} → 8-bit sRGB PNG）", probe.color_transfer)));
    let ff = settings.ffmpeg();
    let mut cmd = Command::new(&ff);
    cmd.args(["-y", "-hide_banner", "-v", "error", "-i"]).arg(input)
        .args(["-frames:v", "1", "-vf", &vf, "-pix_fmt", "rgb24"]).arg(&sdr_png);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = cmd.output().map_err(|e| format!("无法运行 FFmpeg 生成 SDR 底图：{e}"))?;
    if !out.status.success() {
        return Err(format!("FFmpeg HDR→SDR 底图生成失败：{}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    if cancel.load(Ordering::Relaxed) { return Err("已取消".into()); }
    let params = crate::ultrahdr::ComposeParams {
        base_quality: o.quality.clamp(1, 100) as u8,
        gain_quality: if o.gainmap_follow_main { o.quality.clamp(1, 100) as u8 } else { o.gainmap_quality.clamp(1, 100) as u8 },
        peak_nits: if o.gainmap_nits > 0 { Some(o.gainmap_nits) } else { None },
        multichannel: o.gainmap_type == "rgb",
        downsample: o.gainmap_downsample.max(1),
        metadata: o.gainmap_metadata.clone(),
        base_gamut: o.gainmap_base_gamut.clone(),
        hdr_transfer: if effective_trc == o.color_trc { Some(o.color_trc.clone()) } else { None },
    };
    let mut cb = |line: String| {
        let is_warn = line.starts_with('⚠');
        let _ = tx.send(JobEvent::Log(if is_warn { line } else { format!("[gainmap] {line}") }));
    };
    crate::ultrahdr::compose_jpeg(settings, &sdr_png, input, output, &params, &mut cb)?;
    if o.metadata_mode == "StripAll" || o.strip_gps || o.strip_all_exif || o.strip_xmp || o.strip_camera || o.strip_time {
        let _ = tx.send(JobEvent::Log("⚠ GainMap 合成后未执行单独的 exiftool 剥离步骤；请使用元数据编辑页处理输出".into()));
    }
    let _ = tx.send(JobEvent::Progress { percent: Some(100.0), out_time: probe.duration, speed: String::new(), duration: probe.duration });
    let _ = tx.send(JobEvent::Log(format!("✅ 完成：{}", output.display())));
    Ok(())
}

/// ffprobe-powered SSIM + PSNR quality analysis. Returns a human readable report.
pub fn analyze_quality(settings: &Settings, input: &Path, output: &Path) -> Result<String, String> {
    let ff = settings.ffmpeg();
    let run = |filter: &str| -> Result<String, String> {
        let mut cmd = Command::new(&ff);
        cmd.args(["-hide_banner", "-nostats", "-i"]).arg(output).arg("-i").arg(input)
            .args(["-lavfi", filter, "-f", "null", "-"]).stdout(Stdio::null()).stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);
        let out = cmd.output().map_err(|e| format!("无法运行 ffmpeg：{e}"))?;
        Ok(String::from_utf8_lossy(&out.stderr).to_string())
    };
    let ssim_out = run("[0:v][1:v]ssim")?;
    let psnr_out = run("[0:v][1:v]psnr")?;
    let ssim = parse_metric(&ssim_out, "SSIM").unwrap_or_else(|| "—".into());
    let psnr = parse_metric(&psnr_out, "PSNR").unwrap_or_else(|| "—".into());
    let _ = input;
    Ok(format!("SSIM(All): {ssim}\nPSNR(avg): {psnr}"))
}

fn parse_metric(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        if line.contains(key) && line.contains("All:") {
            return line.split("All:").nth(1).map(|s| s.split_whitespace().next().unwrap_or("").to_string());
        }
        if line.contains(key) && line.contains("average:") {
            return line.split("average:").nth(1).map(|s| s.split_whitespace().next().unwrap_or("").to_string());
        }
    }
    None
}

/// Handle used by UI to cancel a running process tree. Currently cancellation is
/// cooperative through the flag checked every 60 ms inside `run_step`.
pub fn cancel_flag() -> Arc<AtomicBool> { Arc::new(AtomicBool::new(false)) }

pub fn spawn_worker(
    settings: Settings,
    input: PathBuf,
    output: PathBuf,
    base_dir: Option<PathBuf>,
    options: Options,
    replace_source: bool,
    cancel: Arc<AtomicBool>,
    tx: mpsc::Sender<JobEvent>,
) -> thread::JoinHandle<()> {
    EXECUTION_PRIORITY.store(settings.priority, Ordering::Relaxed);
    let keep_awake = settings.keep_awake;
    thread::spawn(move || {
        #[cfg(windows)]
        let awake = if keep_awake {
            use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
            unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED); }
            true
        } else { false };
        let root = settings.cache_root();
        let _ = fs::create_dir_all(&root);
        let result = if crate::native::available() && !crate::native::disable_via_env() {
            crate::native::run_convert(&settings, &input, &output, base_dir.as_deref(), &options, replace_source, &cancel, &tx)
        } else {
            execute(&settings, &input, &output, &options, &root, cancel, tx.clone())
        };
        #[cfg(windows)]
        if awake {
            use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS};
            unsafe { SetThreadExecutionState(ES_CONTINUOUS); }
        }
        let _ = tx.send(JobEvent::Done(result));
    })
}
