use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const FORMAT_GROUPS: &[(&str, &[&str])] = &[
    ("PNG", &["png"]),
    ("JPEG", &["jpg", "jpeg", "jpe", "jfif"]),
    ("JPEG XL", &["jxl"]),
    ("JPEG XR", &["jxr", "wdp", "hdp"]),
    ("WebP", &["webp"]),
    ("AVIF", &["avif"]),
    ("TIFF", &["tif", "tiff"]),
    ("HEIC", &["heic", "heif"]),
    ("DNG", &["dng"]),
    ("BMP", &["bmp"]),
    ("GIF", &["gif"]),
    ("📷 RAW-Canon", &["cr2", "cr3", "crw"]),
    ("📷 RAW-Nikon", &["nef", "nrw"]),
    ("📷 RAW-Sony", &["arw", "srf", "sr2"]),
    ("📷 RAW-Fujifilm", &["raf"]),
    ("📷 RAW-Olympus", &["orf"]),
    ("📷 RAW-Panasonic", &["rw2"]),
    ("📷 RAW-Pentax", &["pef", "ptx"]),
    ("📷 RAW-Others", &["srw", "x3f", "3fr", "erf", "kdc", "mef", "mos", "mrw", "rwl", "iiq"]),
    ("MP4", &["mp4", "m4v"]),
    ("MOV", &["mov"]),
    ("MKV", &["mkv"]),
    ("AVI", &["avi"]),
    ("WebM", &["webm"]),
    ("WMV", &["wmv"]),
    ("FLV", &["flv"]),
];

pub const VIDEO_GROUP_NAMES: &[&str] = &["MP4", "MOV", "MKV", "AVI", "WebM", "WMV", "FLV"];
pub const RAW_GROUP_PREFIX: &str = "📷 RAW-";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub ffmpeg_dir: String,
    pub ffmpeg_auto: bool,
    pub output_dir: String,
    pub preserve_structure: bool,
    pub concurrency: u32,
    pub priority: u32,
    pub theme: String,
    pub language: String,
    pub close_to_tray: bool,
    pub cache_dir: String,
    pub auto_use_simd: bool,
    pub enabled_formats: Vec<String>,
    pub tool_paths: HashMap<String, String>,
    pub last_open_dir: String,
    pub keep_awake: bool,
    pub window_w: f32,
    pub window_h: f32,
    pub selected_preset: String,
    pub param_section: usize,
    pub nav_collapsed: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let mut tool_paths = HashMap::new();
        for name in TOOL_NAMES {
            tool_paths.insert((*name).to_string(), String::new());
        }
        Self {
            ffmpeg_dir: String::new(),
            ffmpeg_auto: true,
            output_dir: String::new(),
            preserve_structure: false,
            concurrency: 2,
            priority: 3,
            theme: "dark".into(),
            language: "zh-CN".into(),
            close_to_tray: true,
            cache_dir: String::new(),
            auto_use_simd: true,
            enabled_formats: FORMAT_GROUPS.iter().map(|(n, _)| (*n).to_string()).collect(),
            tool_paths,
            last_open_dir: String::new(),
            keep_awake: true,
            window_w: 1360.0,
            window_h: 860.0,
            selected_preset: String::new(),
            param_section: 0,
            nav_collapsed: false,
        }
    }
}

pub const TOOL_NAMES: &[&str] = &[
    "ffmpeg", "ffprobe", "cjxl", "djxl", "cjpegli", "JxrEncApp", "JxrDecApp", "avifenc", "dngtool",
    "exiftool", "oxipng", "jpegtran", "avifdec",
];

pub const TOOL_LABELS: &[(&str, &str, &str)] = &[
    ("ffmpeg", "FFmpeg", "必需 · 核心编解码"),
    ("ffprobe", "FFprobe", "必需 · 媒体探测"),
    ("cjxl", "cjxl", "推荐 · JPEG XL 编码"),
    ("djxl", "djxl", "推荐 · JPEG XL 解码"),
    ("cjpegli", "cjpegli", "推荐 · JPEG LI 编码"),
    ("JxrEncApp", "JxrEncApp", "推荐 · JPEG XR 编码"),
    ("JxrDecApp", "JxrDecApp", "推荐 · JPEG XR 解码"),
    ("avifenc", "avifenc", "可选 · AVIF / GIF 转 AVIF"),
    ("dngtool", "dngtool", "推荐 · DNG / RAW 管线"),
    ("exiftool", "ExifTool", "可选 · 元数据编辑与隐私清理"),
    ("oxipng", "oxipng", "可选 · PNG 后处理优化"),
    ("jpegtran", "jpegtran", "可选 · JPEG 仅熵编码"),
    ("avifdec", "avifdec", "可选 · 解码辅助"),
];

impl Settings {
    pub fn app_dir() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."))
    }

    pub fn settings_path() -> PathBuf {
        Self::app_dir().join("ffmpegpictureui.settings.json")
    }

    pub fn presets_dir() -> PathBuf {
        Self::app_dir().join("presets")
    }

    pub fn logs_dir() -> PathBuf {
        Self::app_dir().join("logs")
    }

    pub fn cache_root(&self) -> PathBuf {
        if self.cache_dir.trim().is_empty() {
            std::env::temp_dir().join("ffmpegpictureui-rs")
        } else {
            PathBuf::from(self.cache_dir.trim())
        }
    }

    pub fn load() -> Self {
        let path = Self::settings_path();
        fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Settings>(&b).ok())
            .map(|mut s| {
                s.concurrency = s.concurrency.clamp(1, 128);
                for n in TOOL_NAMES {
                    s.tool_paths.entry((*n).to_string()).or_default();
                }
                s
            })
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = Self::settings_path();
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, text).is_ok() {
                let _ = fs::rename(tmp, path);
            }
        }
    }

    pub fn is_english(&self) -> bool {
        self.language.eq_ignore_ascii_case("en-US") || self.language.eq_ignore_ascii_case("en")
    }

    pub fn light(&self) -> bool {
        self.theme.eq_ignore_ascii_case("light")
    }

    pub fn enabled_extensions(&self) -> Vec<String> {
        let mut out = vec![];
        for (name, exts) in FORMAT_GROUPS {
            if self.enabled_formats.iter().any(|n| n == name) {
                out.extend(exts.iter().map(|e| e.to_string()));
            }
        }
        out
    }

    /// Directory scanning filter for the current conversion mode.
    pub fn accepts_for_scan(&self, path: &Path, mode: &str) -> bool {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_lowercase();
        if ext.is_empty() {
            return false;
        }
        let enabled = |group: &str| self.enabled_formats.iter().any(|n| n == group);
        for (name, exts) in FORMAT_GROUPS {
            if !exts.contains(&ext.as_str()) || !enabled(name) {
                continue;
            }
            let is_video = VIDEO_GROUP_NAMES.contains(name);
            let is_raw = name.starts_with(RAW_GROUP_PREFIX);
            let ok = match mode {
                "animation" => is_video || !is_raw,
                "raw" => is_raw || *name == "DNG",
                _ => !is_video && !is_raw,
            };
            if ok {
                return true;
            }
        }
        false
    }

    pub fn tool(&self, name: &str) -> Option<PathBuf> {
        let custom = self.tool_paths.get(name).map(|s| s.trim()).unwrap_or("");
        if !custom.is_empty() {
            let p = PathBuf::from(custom);
            if p.is_file() {
                return Some(p);
            }
        }
        let exe = if cfg!(windows) && !name.to_lowercase().ends_with(".exe") {
            format!("{name}.exe")
        } else {
            name.to_string()
        };
        // 1) FFmpeg directory
        if matches!(name, "ffmpeg" | "ffprobe") && !self.ffmpeg_dir.trim().is_empty() {
            let p = PathBuf::from(self.ffmpeg_dir.trim()).join(&exe);
            if p.is_file() {
                return Some(p);
            }
        }
        // 2) Next to the application
        for sub in ["", "tools", "bin", "ffmpeg", "tools\\ffmpeg", "tools\\ffmpeg\\bin"] {
            let p = if sub.is_empty() { Self::app_dir().join(&exe) } else { Self::app_dir().join(sub).join(&exe) };
            if p.is_file() {
                return Some(p);
            }
        }
        // 2b) Original-engine tool bundle (engine/PLAN) — this is what the native
        // engine host actually uses, so the UI reports the same availability.
        if let Some(engine) = crate::native::engine_dir() {
            let plan = engine.join("PLAN");
            let subs: &[&str] = match name {
                "ffmpeg" | "ffprobe" => &["ffmpeg-full"],
                "cjxl" | "djxl" | "cjpegli" => &["jxl\\bin"],
                "exiftool" => &["exiftool"],
                _ => &["artifacts"],
            };
            for sub in subs {
                let p = plan.join(sub).join(&exe);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        // 3) PATH
        let path = std::env::var_os("PATH").unwrap_or_default();
        for dir in std::env::split_paths(&path) {
            let p = dir.join(&exe);
            if p.is_file() {
                return Some(p);
            }
        }
        // 4) Common install locations
        if matches!(name, "ffmpeg" | "ffprobe") {
            for root in ["C:\\ffmpeg\\bin", "C:\\Program Files\\ffmpeg\\bin", "C:\\ProgramData\\chocolatey\\bin"] {
                let p = Path::new(root).join(&exe);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        None
    }

    pub fn ffmpeg(&self) -> PathBuf {
        self.tool("ffmpeg").unwrap_or_else(|| PathBuf::from(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" }))
    }

    pub fn ffprobe(&self) -> PathBuf {
        self.tool("ffprobe").unwrap_or_else(|| {
            let ff = self.ffmpeg();
            let name = if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" };
            ff.parent().map(|p| p.join(name)).unwrap_or_else(|| PathBuf::from(name))
        })
    }
}
