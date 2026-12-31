mod gainmap;
mod metadata;
mod params;
mod presets;
mod settings;
mod widgets;
mod workbench;

use crate::dialogs;
use crate::engine::{self, JobEvent, ProbeInfo};
use crate::metadata as meta_service;
use crate::model::{self, is_lossless_format, Options, PresetData};
use crate::presets::{self as builtin_presets, BuiltinPreset};
use crate::settings::{Settings, FORMAT_GROUPS};
use crate::tools::{self, ToolInfo};
use crate::tray::TrayAction;
use gpui::{
    AnyElement, ClipboardItem, Context, Div, Entity, ExternalPaths, FontWeight, Image, ImageFormat,
    ScrollHandle, SharedString, Stateful, Window, WindowControlArea, div, img, prelude::*, px,
    relative, rgb, rgba,
};
use gpui_base::slider::SliderValue;
use gpui_component::{
    input::{Input, InputState},
    scroll::ScrollbarMode,
    slider::SliderState,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use widgets::*;

pub const APP_TITLE: &str = "FFmpegPictureUI";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Workbench,
    Parameters,
    Presets,
    Metadata,
    GainMap,
    Settings,
}

impl Page {
    fn title(self, zh: bool) -> &'static str {
        match (self, zh) {
            (Page::Workbench, true) => "工作台",
            (Page::Workbench, false) => "Workbench",
            (Page::Parameters, true) => "转换参数",
            (Page::Parameters, false) => "Parameters",
            (Page::Presets, true) => "预设库",
            (Page::Presets, false) => "Presets",
            (Page::Metadata, true) => "元数据",
            (Page::Metadata, false) => "Metadata",
            (Page::GainMap, true) => "GainMap 合成",
            (Page::GainMap, false) => "GainMap Compose",
            (Page::Settings, true) => "设置",
            (Page::Settings, false) => "Settings",
        }
    }
    fn glyph(self) -> &'static str {
        match self {
            Page::Workbench => "◆",
            Page::Parameters => "☰",
            Page::Presets => "✦",
            Page::Metadata => "▤",
            Page::GainMap => "◐",
            Page::Settings => "⚙",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JobState { Pending, Running, Done, Failed, Cancelled }

impl JobState {
    pub fn label(self, zh: bool) -> &'static str {
        match (self, zh) {
            (JobState::Pending, true) => "等待", (JobState::Pending, false) => "Queued",
            (JobState::Running, true) => "转换中", (JobState::Running, false) => "Running",
            (JobState::Done, true) => "完成", (JobState::Done, false) => "Done",
            (JobState::Failed, true) => "失败", (JobState::Failed, false) => "Failed",
            (JobState::Cancelled, true) => "已取消", (JobState::Cancelled, false) => "Cancelled",
        }
    }
}

pub struct Job {
    pub id: u64,
    pub input: PathBuf,
    pub output: PathBuf,
    pub base_dir: Option<PathBuf>,
    pub options: Options,
    pub state: JobState,
    pub progress: f32,
    pub out_time: f64,
    pub duration: f64,
    pub speed: String,
    pub elapsed_ms: u128,
    pub probe: Option<ProbeInfo>,
    pub log: VecDeque<String>,
    pub command: String,
    pub warnings: Vec<String>,
    pub error: String,
}

impl Job {
    pub fn name(&self) -> String {
        self.input.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
    }
}

pub struct RunningJob {
    pub job_id: u64,
    pub rx: Receiver<JobEvent>,
    pub cancel: Arc<AtomicBool>,
    pub started: Instant,
    pub _handle: JoinHandle<()>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WorkTab { Details, Command, Log }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StatusKind { Info, Success, Warning, Error }

#[derive(Clone)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
    pub hint: String,
}

#[derive(Clone)]
pub struct SelectMenu {
    pub kind: &'static str,
    pub title: String,
    pub hint: String,
    pub options: Vec<SelectOption>,
    pub selected: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Modal {
    ReplaceConfirm,
    FormatFilter,
    SavePreset,
    PresetImportConflict,
}

pub struct PresetEntry {
    pub name: String,
    pub source: &'static str,
    pub data: PresetData,
    pub path: Option<PathBuf>,
}

pub struct GmPair {
    pub sdr: PathBuf,
    pub hdr: PathBuf,
    pub state: JobState,
    pub progress: f32,
    pub message: String,
    pub output: PathBuf,
}

pub struct PictureUi {
    pub page: Page,
    pub options: Options,
    pub settings: Settings,
    pub inputs: HashMap<&'static str, Entity<InputState>>,
    pub quality_slider: Entity<SliderState>,
    pub queue: Vec<Job>,
    pub selected_job: Option<usize>,
    pub running: Vec<RunningJob>,
    pub paused: bool,
    pub next_id: u64,
    pub work_tab: WorkTab,
    pub status: String,
    pub status_kind: StatusKind,
    pub status_at: Option<Instant>,
    pub select_open: Option<SelectMenu>,
    pub modal: Option<Modal>,
    pub replace_ack: bool,
    pub tools: Vec<ToolInfo>,
    pub tools_checked: bool,
    pub param_tab: usize,
    pub work_scroll: ScrollHandle,
    pub queue_scroll: ScrollHandle,
    pub detail_scroll: ScrollHandle,
    pub param_scroll: ScrollHandle,
    pub preset_scroll: ScrollHandle,
    pub preset_detail_scroll: ScrollHandle,
    pub meta_scroll: ScrollHandle,
    pub settings_scroll: ScrollHandle,
    pub gm_scroll: ScrollHandle,
    pub preset_entries: Vec<PresetEntry>,
    pub preset_selected: Option<usize>,
    pub preset_source_filter: usize,
    pub preset_preview_scroll: ScrollHandle,
    pub meta_file: Option<PathBuf>,
    pub meta_values: HashMap<String, String>,
    pub meta_loaded: HashMap<String, String>,
    pub meta_inputs: HashMap<&'static str, Entity<InputState>>,
    pub meta_status: String,
    pub meta_category: usize,
    pub meta_loading: bool,
    pub meta_undo_stack: Vec<HashMap<String, String>>,
    pub gm_sdr: Option<PathBuf>,
    pub gm_hdr: Option<PathBuf>,
    pub gm_pairs: Vec<GmPair>,
    pub gm_format: String,
    pub gm_encoder: String,
    pub gm_metadata: String,
    pub gm_base_gamut: String,
    pub gm_multichannel: bool,
    pub gm_downsample: u32,
    pub gm_peak_nits: String,
    pub gm_base_quality: u8,
    pub gm_gain_quality: u8,
    pub gm_log: Vec<String>,
    pub gm_running: bool,
    pub gm_cancel: Option<Arc<AtomicBool>>,
    pub preset_name_error: String,
    pub format_scroll: ScrollHandle,
    pub queue_filter: usize, // 0 all, 1 errors, 2 warnings
    pub analysis: HashMap<u64, String>,
    pub analysis_running: HashSet<u64>,
    pub close_to_tray_flag: Arc<AtomicBool>,
    pub tray_rx: Option<Receiver<TrayAction>>,
    pub tray_available: Option<Arc<AtomicBool>>,
}

impl PictureUi {
    pub fn new(mut settings: Settings, window: &mut Window, cx: &mut Context<Self>) -> Self {
        settings.concurrency = settings.concurrency.clamp(1, 128);
        let options = Options::default();
        let mut inputs = HashMap::new();
        let initial: Vec<(&'static str, String)> = vec![
            ("quality", options.quality.to_string()),
            ("max_dimension", options.max_dimension.to_string()),
            ("anim_fps", String::new()),
            ("anim_loop", options.anim_loop.to_string()),
            ("anim_scale_w", options.anim_scale_w.to_string()),
            ("anim_duration", String::new()),
            ("png_dpi", options.png_dpi.to_string()),
            ("thumbnail_size", options.thumbnail_size.to_string()),
            ("thumbnail_quality", options.thumbnail_quality.to_string()),
            ("avif_cpu_used", options.avif_cpu_used.to_string()),
            ("avif_svt_preset", options.avif_svt_preset.to_string()),
            ("avif_denoise", options.avif_denoise.to_string()),
            ("avif_nvenc_aq", options.avif_nvenc_aq.to_string()),
            ("avif_hw_level", options.avif_hw_level.to_string()),
            ("webp_compression", options.webp_compression.to_string()),
            ("jxl_effort", options.jxl_effort.to_string()),
            ("cjxl_effort", options.cjxl_effort.to_string()),
            ("cjxl_photon_iso", options.cjxl_photon_iso.to_string()),
            ("cjpegli_psnr", "0".into()),
            ("tiff_dpi", options.tiff_dpi.to_string()),
            ("dng_jxl_quality", options.dng_jxl_quality.to_string()),
            ("dng_jxl_effort", options.dng_jxl_effort.to_string()),
            ("dng_jxl_decode_speed", options.dng_jxl_decode_speed.to_string()),
            ("gainmap_quality", options.gainmap_quality.to_string()),
            ("gainmap_nits", options.gainmap_nits.to_string()),
            ("threads", options.threads.to_string()),
            ("concurrency", settings.concurrency.to_string()),
            ("max_queue", "16".into()),
            ("output_dir", settings.output_dir.clone()),
            ("ffmpeg_dir", settings.ffmpeg_dir.clone()),
            ("cache_dir", settings.cache_dir.clone()),
            ("preset_name", String::new()),
            ("preset_search", String::new()),
            ("meta_search", String::new()),
            ("gm_base_quality", "90".into()),
            ("gm_gain_quality", "75".into()),
            ("gm_peak_nits", String::new()),
        ];
        let mut fields: Vec<(&'static str, String)> = initial;
        for (key, _, _) in crate::settings::TOOL_LABELS {
            let key_static = tool_input_key(key);
            fields.push((key_static, settings.tool_paths.get(*key).cloned().unwrap_or_default()));
        }
        for (key, value) in fields {
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(value.clone())
                    .placeholder(placeholder_for(key))
            });
            cx.observe_in(&input, window, move |this, entity, window, cx| {
                let value = entity.read(cx).value().to_string();
                this.on_text_changed(key, value, window, cx);
            })
            .detach();
            inputs.insert(key, input);
        }
        let quality_slider = cx.new(|_| {
            SliderState::new().min(0.).max(100.).step(1.).default_value(options.quality as f32)
        });
        cx.observe_in(&quality_slider, window, move |this, entity, window, cx| {
            let v = match entity.read(cx).value() { SliderValue::Single(v) => v.round() as i32, _ => return };
            let v = v.clamp(0, 100);
            if v != this.options.quality {
                this.options.quality = v;
                this.set_input("quality", v.to_string(), window, cx);
                this.after_option_change(cx);
            }
        })
        .detach();
        let mut meta_inputs: HashMap<&'static str, Entity<InputState>> = HashMap::new();
        for (label, tag, _) in meta_service::FIELDS {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(*label));
            let label_owned = label.to_string();
            cx.observe_in(&input, window, move |this, entity, _, cx| {
                let v = entity.read(cx).value().to_string();
                if this.meta_values.get(&label_owned) != Some(&v) {
                    this.meta_values.insert(label_owned.clone(), v);
                    cx.notify();
                }
            })
            .detach();
            meta_inputs.insert(*tag, input);
        }
        let preset_entries = load_presets();
        let preset_selected = preset_entries.iter().position(|p| p.name == settings.selected_preset).or(Some(0));
        let param_tab = settings.param_section.min(7);
        let close_to_tray_flag = Arc::new(AtomicBool::new(settings.close_to_tray));
        let mut app = Self {
            page: Page::Workbench,
            options,
            settings,
            inputs,
            quality_slider,
            queue: vec![],
            selected_job: None,
            running: vec![],
            paused: false,
            next_id: 1,
            work_tab: WorkTab::Details,
            status: String::new(),
            status_kind: StatusKind::Info,
            status_at: None,
            select_open: None,
            modal: None,
            replace_ack: false,
            tools: vec![],
            tools_checked: false,
            param_tab,
            work_scroll: ScrollHandle::new(),
            queue_scroll: ScrollHandle::new(),
            detail_scroll: ScrollHandle::new(),
            param_scroll: ScrollHandle::new(),
            preset_scroll: ScrollHandle::new(),
            preset_detail_scroll: ScrollHandle::new(),
            meta_scroll: ScrollHandle::new(),
            settings_scroll: ScrollHandle::new(),
            gm_scroll: ScrollHandle::new(),
            preset_entries,
            preset_selected,
            preset_source_filter: 0,
            preset_preview_scroll: ScrollHandle::new(),
            meta_file: None,
            meta_values: HashMap::new(),
            meta_loaded: HashMap::new(),
            meta_inputs,
            meta_status: String::new(),
            meta_category: 0,
            meta_loading: false,
            meta_undo_stack: vec![],
            gm_sdr: None,
            gm_hdr: None,
            gm_pairs: vec![],
            gm_format: "jpg".into(),
            gm_encoder: "cjpegli".into(),
            gm_metadata: "iso".into(),
            gm_base_gamut: "srgb".into(),
            gm_multichannel: true,
            gm_downsample: 2,
            gm_peak_nits: String::new(),
            gm_base_quality: 90,
            gm_gain_quality: 75,
            gm_log: vec![],
            gm_running: false,
            gm_cancel: None,
            preset_name_error: String::new(),
            format_scroll: ScrollHandle::new(),
            queue_filter: 0,
            analysis: HashMap::new(),
            analysis_running: HashSet::new(),
            close_to_tray_flag,
            tray_rx: None,
            tray_available: None,
        };
        #[cfg(windows)]
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let main_hwnd = HasWindowHandle::window_handle(window)
                .ok()
                .and_then(|h| match h.as_raw() {
                    RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
                    _ => None,
                })
                .unwrap_or(0);
            if main_hwnd != 0 {
                if let Some(tray) = crate::tray::start(main_hwnd, app.close_to_tray_flag.clone()) {
                    app.tray_rx = Some(tray.rx);
                    let available = tray.available.clone();
                    app.tray_available = Some(tray.available);
                    let flag = app.close_to_tray_flag.clone();
                    window.on_window_should_close(cx, move |_window, _app| {
                        if flag.load(Ordering::SeqCst) && available.load(Ordering::SeqCst) {
                            unsafe {
                                windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(main_hwnd as _, 0);
                            }
                            false
                        } else {
                            true
                        }
                    });
                }
            }
        }
        app.refresh_tools(false, cx);
        // Periodic scheduler tick: drains worker channels, dispatches waiting jobs.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(90)).await;
                if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        // One-second tick for the GainMap queue and timestamps.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(800)).await;
                if this.update(cx, |this, cx| { this.expire_status(cx); }).is_err() {
                    break;
                }
            }
        })
        .detach();
        #[cfg(feature = "visual-check")]
        if let Ok(dir) = std::env::var("PICTUREUI_SNAPSHOTS") {
            let dir = PathBuf::from(dir);
            let _ = fs::create_dir_all(&dir);
            let e2e = std::env::var("PICTUREUI_E2E").ok().map(PathBuf::from);
            let meta_file = std::env::var("PICTUREUI_META_FILE").ok().map(PathBuf::from);
            let gm_base = std::env::var("PICTUREUI_GM_BASE").ok().map(PathBuf::from);
            let gm_hdr = std::env::var("PICTUREUI_GM_HDR").ok().map(PathBuf::from);
            cx.spawn_in(window, async move |this, cx| {
                let _ = fs::write(dir.join("capture.log"), "spawned\n");
                cx.background_executor().timer(Duration::from_millis(700)).await;
                let _ = std::fs::OpenOptions::new().append(true).open(dir.join("capture.log")).and_then(|mut f| std::io::Write::write_all(&mut f, b"timer done\n"));
                if std::env::var("PICTUREUI_LIGHT").is_ok() {
                    let _ = this.update_in(cx, |app: &mut PictureUi, _w, cx| {
                        app.settings.theme = "light".into();
                        gpui_component::Theme::change(gpui_component::ThemeMode::Light, None, cx);
                        cx.notify();
                    });
                    cx.background_executor().timer(Duration::from_millis(200)).await;
                }
                if let Some(path) = meta_file {
                    let _ = this.update_in(cx, |app: &mut PictureUi, w, cx| {
                        app.open_metadata_for(path, w, cx);
                    });
                    cx.background_executor().timer(Duration::from_millis(1400)).await;
                }
                if let (Some(base), Some(hdr)) = (gm_base, gm_hdr) {
                    let _ = this.update_in(cx, |app: &mut PictureUi, _w, cx| {
                        app.page = Page::GainMap;
                        app.gm_format = "jpg".into();
                        app.gm_sdr = Some(base);
                        app.gm_hdr = Some(hdr);
                        app.gm_add_pair(cx);
                        app.gm_start(cx);
                    });
                    for _ in 0..400 {
                        cx.background_executor().timer(Duration::from_millis(100)).await;
                        let done = this.update(cx, |app, _| !app.gm_running && !app.gm_pairs.is_empty() && app.gm_pairs.iter().all(|p| matches!(p.state, JobState::Done | JobState::Failed | JobState::Cancelled))).unwrap_or(true);
                        if done { break; }
                    }
                    let log = this.update(cx, |app, _| format!("{:?}\n{}", app.gm_pairs.iter().map(|p| p.state).collect::<Vec<_>>(), app.gm_log.join("\n"))).unwrap_or_default();
                    let _ = fs::write(dir.join("gm-log.txt"), log);
                    cx.background_executor().timer(Duration::from_millis(250)).await;
                }
                let shots: [(usize, Page, usize); 9] = [
                    (0, Page::Workbench, 0), (1, Page::Parameters, 0), (2, Page::Parameters, 3),
                    (3, Page::Presets, 0), (4, Page::Metadata, 0), (5, Page::GainMap, 0),
                    (6, Page::Settings, 0), (7, Page::Parameters, 1), (8, Page::Parameters, 2),
                ];
                for (i, page, tab) in shots {
                    let _ = std::fs::OpenOptions::new().append(true).open(dir.join("capture.log")).and_then(|mut f| std::io::Write::write_all(&mut f, format!("shot {i}\n").as_bytes()));
                    let _ = this.update_in(cx, |app: &mut PictureUi, _w, cx| {
                        app.page = page;
                        if page == Page::Parameters { app.param_tab = tab; }
                        app.select_open = None;
                        cx.notify();
                    });
                    cx.background_executor().timer(Duration::from_millis(320)).await;
                    cx.update(|w, app| {
                        w.refresh();
                        w.draw(app).clear(app);
                        if let Ok(img) = w.render_to_image() {
                            let _ = img.save(dir.join(format!("ui-{i:02}.png")));
                        }
                    });
                }
                if let Some(input) = e2e {
                    let _ = this.update_in(cx, |app: &mut PictureUi, w, cx| {
                        app.page = Page::Workbench;
                        app.add_paths(vec![input.clone()], w, cx);
                    });
                    cx.background_executor().timer(Duration::from_millis(350)).await;
                    cx.update(|w, app| {
                        w.refresh(); w.draw(app).clear(app);
                        if let Ok(img) = w.render_to_image() { let _ = img.save(dir.join("e2e-queued.png")); }
                    });
                    let _ = this.update_in(cx, |app: &mut PictureUi, _w, cx| { app.start_queue(cx); });
                    for _ in 0..600 {
                        cx.background_executor().timer(Duration::from_millis(100)).await;
                        let done = this.update(cx, |app, _| app.running.is_empty() && app.queue.iter().all(|j| j.state != JobState::Pending && j.state != JobState::Running)).unwrap_or(true);
                        if done { break; }
                    }
                    let summary = this.update(cx, |app, _| app.queue.iter().map(|j| format!("{:?}|{}|{}|{}", j.state, j.input.display(), j.output.display(), j.error.replace('\n', " / "))).collect::<Vec<_>>().join("\n")).unwrap_or_default();
                    let log = this.update(cx, |app, _| app.queue.first().map(|j| j.log.iter().cloned().collect::<Vec<_>>().join("\n")).unwrap_or_default()).unwrap_or_default();
                    let _ = fs::write(dir.join("e2e-result.txt"), format!("{summary}\n---LOG---\n{log}"));
                    let _ = this.update_in(cx, |app: &mut PictureUi, _w, cx| { app.work_tab = WorkTab::Details; app.selected_job = Some(0); cx.notify(); });
                    cx.background_executor().timer(Duration::from_millis(300)).await;
                    cx.update(|w, app| {
                        w.refresh(); w.draw(app).clear(app);
                        if let Ok(img) = w.render_to_image() { let _ = img.save(dir.join("e2e-finished.png")); }
                    });
                }
                cx.update(|w, _| w.remove_window());
            }).detach();
        }
        app
    }

    pub fn t(&self, zh: &'static str, en: &'static str) -> &'static str {
        if self.settings.is_english() { en } else { zh }
    }
    pub fn pal(&self) -> Palette { Palette::of(self.settings.light()) }

    pub fn set_status(&mut self, kind: StatusKind, msg: impl Into<String>) {
        self.status = msg.into();
        self.status_kind = kind;
        self.status_at = Some(Instant::now());
    }

    fn expire_status(&mut self, cx: &mut Context<Self>) {
        if self.status_at.is_some_and(|t| t.elapsed() > Duration::from_secs(9)) && self.status_kind != StatusKind::Error {
            self.status.clear();
            self.status_at = None;
            cx.notify();
        }
    }

    pub fn set_input(&mut self, key: &'static str, value: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = self.inputs.get(key) {
            if input.read(cx).value().as_ref() != value {
                input.update(cx, |state, cx| state.set_value(value, window, cx));
            }
        }
    }

    pub fn after_option_change(&mut self, cx: &mut Context<Self>) {
        self.sync_pending();
        cx.notify();
    }

    pub fn sync_pending(&mut self) {
        let options = self.options.clone();
        let settings = &self.settings;
        for job in self.queue.iter_mut().filter(|j| j.state == JobState::Pending) {
            job.options = options.clone();
            job.output = if job.options.format == "jpg" && job.options.jpeg_encoder == "EntropyOnly" && job.options.jpeg_replace_source {
                job.input.clone()
            } else {
                engine::output_path(&job.input, settings, &job.options, job.base_dir.as_deref())
            };
            job.command.clear();
            job.warnings.clear();
            job.progress = 0.0;
        }
    }

    pub fn on_text_changed(&mut self, key: &'static str, value: String, window: &mut Window, cx: &mut Context<Self>) {
        let trimmed = value.trim();
        let parse_u32 = |s: &str, lo: u32, hi: u32| -> Option<u32> { s.parse::<u32>().ok().map(|v| v.clamp(lo, hi)) };
        let parse_i32 = |s: &str, lo: i32, hi: i32| -> Option<i32> { s.parse::<i32>().ok().map(|v| v.clamp(lo, hi)) };
        let changed = match key {
            "quality" => {
                if let Some(v) = parse_i32(trimmed, 0, 100) {
                    if v != self.options.quality {
                        self.options.quality = v;
                        self.push_slider(v, window, cx);
                        true
                    } else { false }
                } else { false }
            }
            "max_dimension" => set_num(&mut self.options.max_dimension, parse_u32(trimmed, 1, 7680)),
            "anim_fps" => set_opt_num(&mut self.options.anim_fps, if trimmed.is_empty() { Some(None) } else { parse_u32(trimmed, 1, 240).map(Some) }),
            "anim_loop" => set_num(&mut self.options.anim_loop, parse_i32(trimmed, -1, 65535)),
            "anim_scale_w" => set_num(&mut self.options.anim_scale_w, parse_u32(trimmed, 0, 16384)),
            "anim_duration" => set_opt_num_f64(&mut self.options.anim_duration, if trimmed.is_empty() { Some(None) } else { trimmed.parse::<f64>().ok().filter(|v| *v > 0.0).map(Some) }),
            "png_dpi" => set_num(&mut self.options.png_dpi, parse_u32(trimmed, 0, 2400)),
            "thumbnail_size" => set_num(&mut self.options.thumbnail_size, parse_u32(trimmed, 16, 512)),
            "thumbnail_quality" => set_num(&mut self.options.thumbnail_quality, parse_u32(trimmed, 1, 100)),
            "avif_cpu_used" => set_num(&mut self.options.avif_cpu_used, parse_u32(trimmed, 0, 8)),
            "avif_svt_preset" => set_num(&mut self.options.avif_svt_preset, parse_u32(trimmed, 0, 13)),
            "avif_denoise" => set_num(&mut self.options.avif_denoise, parse_u32(trimmed, 0, 50)),
            "avif_nvenc_aq" => set_num(&mut self.options.avif_nvenc_aq, parse_u32(trimmed, 1, 15)),
            "avif_hw_level" => set_num(&mut self.options.avif_hw_level, parse_u32(trimmed, 1, 7)),
            "webp_compression" => set_num(&mut self.options.webp_compression, parse_u32(trimmed, 0, 6)),
            "jxl_effort" => set_num(&mut self.options.jxl_effort, parse_u32(trimmed, 1, 9)),
            "cjxl_effort" => set_num(&mut self.options.cjxl_effort, parse_u32(trimmed, 1, 9)),
            "cjxl_photon_iso" => set_num(&mut self.options.cjxl_photon_iso, parse_u32(trimmed, 0, 3200)),
            "cjpegli_psnr" => { if let Ok(v) = trimmed.parse::<f32>() { let v = v.clamp(0.0, 60.0); if (v - self.options.cjpegli_psnr).abs() > 1e-6 { self.options.cjpegli_psnr = v; true } else { false } } else { false } }
            "tiff_dpi" => set_num(&mut self.options.tiff_dpi, parse_u32(trimmed, 0, 2400)),
            "dng_jxl_quality" => set_num(&mut self.options.dng_jxl_quality, parse_u32(trimmed, 0, 100)),
            "dng_jxl_effort" => set_num(&mut self.options.dng_jxl_effort, parse_u32(trimmed, 1, 9)),
            "dng_jxl_decode_speed" => set_num(&mut self.options.dng_jxl_decode_speed, parse_u32(trimmed, 1, 4)),
            "gainmap_quality" => set_num(&mut self.options.gainmap_quality, parse_u32(trimmed, 1, 100)),
            "gainmap_nits" => set_num(&mut self.options.gainmap_nits, parse_u32(trimmed, 200, 10000)),
            "threads" => set_num(&mut self.options.threads, parse_u32(trimmed, 1, 64)),
            "concurrency" => {
                if let Some(v) = parse_u32(trimmed, 1, 128) {
                    if v != self.settings.concurrency { self.settings.concurrency = v; true } else { false }
                } else { false }
            }
            "output_dir" => { let v = trimmed.to_string(); if v != self.settings.output_dir { self.settings.output_dir = v; true } else { false } }
            "ffmpeg_dir" => { let v = trimmed.to_string(); if v != self.settings.ffmpeg_dir { self.settings.ffmpeg_dir = v; true } else { false } }
            "cache_dir" => { let v = trimmed.to_string(); if v != self.settings.cache_dir { self.settings.cache_dir = v; true } else { false } }
            "gm_base_quality" => { if let Some(v) = parse_u32(trimmed, 0, 100) { let v = v as u8; if v != self.gm_base_quality { self.gm_base_quality = v; true } else { false } } else { false } }
            "gm_gain_quality" => { if let Some(v) = parse_u32(trimmed, 0, 100) { let v = v as u8; if v != self.gm_gain_quality { self.gm_gain_quality = v; true } else { false } } else { false } }
            "gm_peak_nits" => { if self.gm_peak_nits != trimmed { self.gm_peak_nits = trimmed.to_string(); true } else { false } }
            _ if key.starts_with("tool_") => {
                if let Some(tool_key) = tool_key_from_input(key) {
                    let v = trimmed.to_string();
                    if self.settings.tool_paths.get(tool_key) != Some(&v) {
                        self.settings.tool_paths.insert(tool_key.to_string(), v);
                        true
                    } else { false }
                } else { false }
            }
            _ => false,
        };
        let _ = window;
        if changed {
            if matches!(key, "ffmpeg_dir") {
                // tools are re-detected explicitly, not on every keystroke
            }
            self.after_option_change(cx);
            cx.notify();
        }
    }

    pub fn push_slider(&mut self, value: i32, window: &mut Window, cx: &mut Context<Self>) {
        self.quality_slider.update(cx, |state, cx| state.set_value(value as f32, window, cx));
    }

    pub fn open_select(&mut self, kind: &'static str, cx: &mut Context<Self>) {
        let menu = self.select_spec(kind);
        self.select_open = Some(menu);
        cx.notify();
    }

    fn opt(&self, value: &str, label: &str, hint: &str) -> SelectOption {
        SelectOption { value: value.into(), label: label.into(), hint: hint.into() }
    }

    pub fn select_spec(&self, kind: &'static str) -> SelectMenu {
        let o = &self.options;
        let zh = !self.settings.is_english();
        let mut options: Vec<SelectOption> = vec![];
        let mut title = String::new();
        let mut hint = String::new();
        let mut selected = String::new();
        let mut simple = |items: &[(&str, &str)], cur: &str| -> Vec<SelectOption> {
            items.iter().map(|(v, l)| SelectOption { value: (*v).into(), label: (*l).into(), hint: String::new() }).collect()
        };
        match kind {
            "mode" => {
                title = if zh { "转换模式".into() } else { "Conversion mode".into() };
                options = vec![
                    self.opt("static", if zh { "静态图片" } else { "Still image" }, if zh { "每张输入输出一张静态图" } else { "One still image per input" }),
                    self.opt("animation", if zh { "动图 / 视频" } else { "Animation / video" }, if zh { "GIF、APNG、动态 WebP / AVIF / JXL / WebM" } else { "GIF, APNG, animated WebP / AVIF / JXL / WebM" }),
                    self.opt("raw", if zh { "RAW 照片" } else { "RAW photo" }, if zh { "相机 RAW / DNG，经 dngtool 解码或输出 DNG" } else { "Camera RAW / DNG through dngtool" }),
                ];
                selected = o.mode.clone();
            }
            "format" => {
                title = if zh { "输出格式" } else { "Output format" }.into();
                options = model::FORMATS.iter().map(|(v, l, h)| SelectOption { value: (*v).into(), label: (*l).into(), hint: (*h).into() }).collect();
                selected = o.format.clone();
            }
            "encoder" => {
                title = if zh { "编码器" } else { "Encoder" }.into();
                hint = if zh { "不同格式提供各自的编码后端；仅显示可用的选项。" } else { "Encoder backends are format specific." }.into();
                match o.format.as_str() {
                    "jpg" => {
                        options = vec![
                            self.opt("Ffmpeg", "FFmpeg · mjpeg", if zh { "内置编码器，兼容性最好" } else { "Built-in encoder" }),
                            self.opt("Cjpegli", "cjpegli · JPEG LI", if zh { "外部编码器，感知质量与体积更优" } else { "External JPEG LI encoder" }),
                            self.opt("EntropyOnly", "jpegtran · 仅熵编码", if zh { "不重编码：只优化 Huffman 表与结构" } else { "Lossless Huffman re-optimisation only" }),
                        ];
                        selected = o.jpeg_encoder.clone();
                    }
                    "jxl" => {
                        options = vec![
                            self.opt("ffmpeg", "FFmpeg · libjxl", if zh { "内置 libjxl，支持静图与动图" } else { "Built-in libjxl" }),
                            self.opt("cjxl", "cjxl · 外部编码器", if zh { "支持 JPEG 无损重封装、渐进式与光子噪声" } else { "JPEG lossless repack, progressive, photon noise" }),
                        ];
                        selected = if o.jxl_encoder_cjxl { "cjxl".into() } else { "ffmpeg".into() };
                    }
                    "avif" => {
                        options = vec![
                            self.opt("libaom-av1", "libaom-av1", if zh { "软件编码 · 支持 4:4:4 / 10-bit / 无损" } else { "Software · 4:4:4 / 10-bit / lossless" }),
                            self.opt("libsvtav1", "libsvtav1", if zh { "软件编码 · 快速 · 仅 4:2:0" } else { "Software · fast · 4:2:0" }),
                            self.opt("av1_nvenc", "av1_nvenc", if zh { "NVIDIA 硬件 · 需要支持 AV1 的显卡" } else { "NVIDIA hardware AV1" }),
                            self.opt("av1_qsv", "av1_qsv", if zh { "Intel Quick Sync 硬件" } else { "Intel Quick Sync" }),
                            self.opt("av1_amf", "av1_amf", if zh { "AMD AMF 硬件" } else { "AMD AMF" }),
                            self.opt("av1_vaapi", "av1_vaapi", if zh { "VAAPI（Linux）" } else { "VAAPI" }),
                        ];
                        selected = if o.encoder.is_empty() { "libaom-av1".into() } else { o.encoder.clone() };
                    }
                    _ => {
                        let name = if o.encoder.is_empty() { model::default_ffmpeg_encoder(&o.format).to_string() } else { o.encoder.clone() };
                        options.push(self.opt(&name, &format!("FFmpeg · {name}"), ""));
                        selected = name;
                    }
                }
            }
            "chroma" => { title = "色度子采样".into(); options = simple(&[("auto", "auto"), ("4:4:4", "4:4:4"), ("4:2:2", "4:2:2"), ("4:2:0", "4:2:0")], ""); selected = o.chroma.clone(); }
            "bit_depth" => { title = "位深".into(); options = simple(&[("auto", "auto"), ("8", "8-bit"), ("10", "10-bit"), ("12", "12-bit"), ("16", "16-bit")], ""); selected = o.bit_depth.clone(); }
            "out_matrix" => { title = "输出矩阵".into(); options = simple(&[("auto", "auto"), ("rgb", "rgb / gbr"), ("bt709", "bt709"), ("bt601", "bt601"), ("bt470bg", "bt470bg"), ("smpte170m", "smpte170m"), ("bt2020nc", "bt2020nc"), ("ycgco", "ycgco"), ("xyb", "xyb（JXL / cjpegli）")], ""); selected = o.color_out_matrix.clone(); }
            "png_pred" => { title = "PNG 预测模式".into(); options = simple(&[("none", "none"), ("sub", "sub"), ("up", "up"), ("avg", "avg"), ("paeth", "paeth"), ("mixed", "mixed")], ""); selected = o.png_pred.clone(); }
            "png_optimizer" => { title = "PNG 后处理优化器".into(); options = simple(&[("off", "关闭"), ("default", "default · oxipng -o 2"), ("max", "max · oxipng 高强度"), ("zopfli15", "zopfli 15 次迭代"), ("zopfli30", "zopfli 30 次迭代")], ""); selected = o.png_optimizer.clone(); }
            "jpeg_huffman" => { title = "JPEG Huffman 表".into(); options = simple(&[("optimal", "optimal"), ("default", "default")], ""); selected = o.jpeg_huffman.clone(); }
            "jpeg_dct" => { title = "JPEG DCT 算法".into(); options = simple(&[("auto", "auto"), ("int", "int"), ("fastint", "fastint")], ""); selected = o.jpeg_dct.clone(); }
            "jpeg_prog" => { title = "JPEG 渐进模式".into(); options = simple(&[("-1", "自动"), ("0", "基线"), ("2", "渐进")], ""); selected = o.jpeg_progressive.to_string(); }
            "cjpegli_chroma" => { title = "cjpegli 色度子采样".into(); options = simple(&[("auto", "auto"), ("444", "4:4:4"), ("422", "4:2:2"), ("420", "4:2:0"), ("440", "4:4:0")], ""); selected = o.cjpegli_chroma.clone(); }
            "cjpegli_prog" => { title = "cjpegli 渐进模式".into(); options = simple(&[("-1", "自动（cjpegli 默认渐进）"), ("0", "基线"), ("2", "渐进")], ""); selected = o.cjpegli_progressive.to_string(); }
            "cjpegli_backend" => { title = "cjpegli 编码后端".into(); options = simple(&[("libjpeg", "libjpeg"), ("sjpeg", "sjpeg")], ""); selected = o.cjpegli_backend.clone(); }
            "jpeg_entropy_level" => { title = "熵编码优化档位".into(); options = simple(&[("Basic", "基础 · Huffman 优化"), ("Aggressive", "激进 · 再清理结构冗余")], ""); selected = o.jpeg_entropy_level.clone(); }
            "jpeg_entropy_gm_meta" => { title = "GainMap 元数据承载".into(); options = simple(&[("iso", "ISO 21496-1"), ("xmp", "XMP hdrgm"), ("both", "两者")], ""); selected = o.jpeg_entropy_gainmap_metadata.clone(); }
            "webp_preset" => { title = "WebP 预设".into(); options = simple(&[("picture", "picture"), ("photo", "photo"), ("drawing", "drawing"), ("icon", "icon"), ("text", "text"), ("default", "default"), ("none", "none")], ""); selected = o.webp_preset.clone(); }
            "avif_tune" => { title = "libaom tune".into(); options = simple(&[("Default", "默认"), ("IQ", "IQ · 图像优化（allintra）"), ("PSNR", "PSNR"), ("SSIM", "SSIM")], ""); selected = o.avif_tune.clone(); }
            "avif_svt_tune" => { title = "SVT-AV1 tune".into(); options = simple(&[("VMAF", "VMAF · 主观质量"), ("PSNR", "PSNR"), ("SSIM", "SSIM"), ("MS_SSIM", "MS-SSIM"), ("VQ", "VQ")], ""); selected = o.avif_svt_tune.clone(); }
            "avif_aq" => { title = "libaom AQ 模式".into(); options = simple(&[("", "默认"), ("variance", "variance · 照片"), ("complexity", "complexity · 混合内容")], ""); selected = o.avif_aq_mode.clone(); }
            "avif_hw_preset" => {
                title = "硬件编码预设".into();
                let enc = o.encoder.to_lowercase();
                let values: &[(&str, &str)] = if enc.contains("nvenc") { &[("p1", "p1 · 最快"), ("p2", "p2"), ("p3", "p3"), ("p4", "p4 · 平衡"), ("p5", "p5"), ("p6", "p6"), ("p7", "p7 · 最高质量")] }
                else if enc.contains("qsv") { &[("veryfast", "veryfast"), ("faster", "faster"), ("fast", "fast"), ("medium", "medium"), ("slow", "slow"), ("slower", "slower"), ("veryslow", "veryslow")] }
                else { &[("speed", "speed"), ("balanced", "balanced"), ("quality", "quality"), ("high_quality", "high_quality")] };
                options = simple(values, "");
                selected = o.avif_hw_preset.clone();
            }
            "tiff_compression" => { title = "TIFF 压缩算法".into(); options = simple(&[("lzw", "LZW"), ("deflate", "Deflate"), ("packbits", "PackBits"), ("raw", "不压缩 (raw)")], ""); selected = o.tiff_compression.clone(); }
            "dng_compression" => { title = "DNG 压缩方式".into(); options = simple(&[("0", "无损 JPEG"), ("1", "JPEG XL（DNG 1.7）")], ""); selected = o.dng_compression.to_string(); }
            "dng_bit_depth" => { title = "DNG 位深".into(); options = simple(&[("8", "8-bit"), ("16", "16-bit")], ""); selected = o.dng_bit_depth.to_string(); }
            "dng_highlight" => { title = "高光模式".into(); options = simple(&[("0", "裁剪"), ("1", "高光恢复"), ("2", "无裁剪 / blend")], ""); selected = o.dng_highlight.to_string(); }
            "color_space" => { title = "快速色彩空间".into(); hint = "选择后自动填入目标原色 / 传递函数 / 矩阵。".into(); options = simple(&[("auto", "auto · 保持源色彩"), ("sRGB", "sRGB"), ("BT.709", "BT.709"), ("Display P3", "Display P3"), ("P3 PQ", "P3 PQ"), ("BT.2020 PQ", "BT.2020 PQ"), ("BT.2020 HLG", "BT.2020 HLG")], ""); selected = o.color_space.clone(); }
            "color_primaries" => { title = "原色 (primaries)".into(); options = simple(&[("auto", "auto"), ("bt709", "bt709"), ("bt2020", "bt2020"), ("smpte432", "smpte432 / Display P3")], ""); selected = o.color_primaries.clone(); }
            "color_trc" => { title = "传递函数 (transfer)".into(); options = simple(&[("auto", "auto"), ("iec61966-2-1", "sRGB (iec61966-2-1)"), ("bt709", "bt709"), ("smpte2084", "PQ (smpte2084)"), ("arib-std-b67", "HLG (arib-std-b67)"), ("linear", "linear")], ""); selected = o.color_trc.clone(); }
            "color_matrix" => { title = "输入矩阵 (colorspace)".into(); options = simple(&[("auto", "auto"), ("bt709", "bt709"), ("bt2020nc", "bt2020nc"), ("bt470bg", "bt470bg"), ("smpte170m", "smpte170m"), ("gbr", "gbr / rgb")], ""); selected = o.color_matrix.clone(); }
            "color_range" => { title = "色彩范围".into(); options = simple(&[("auto", "auto · 跟随输入"), ("tv", "tv / limited"), ("pc", "pc / full")], ""); selected = o.color_range.clone(); }
            "tone_map" => { title = "HDR → SDR 色调映射".into(); options = simple(&[("auto", "auto · 默认 Mobius"), ("none", "none · 不映射"), ("reinhard", "reinhard"), ("hable", "hable"), ("mobius", "mobius"), ("bt2446a", "bt2446a")], ""); selected = o.color_tone_map.clone(); }
            "color_engine" => { title = "色彩执行路径".into(); options = simple(&[("auto", "auto"), ("engine", "engine · 强制自研引擎"), ("legacy", "legacy · 传统 FFmpeg 链")], ""); selected = o.color_engine.clone(); }
            "raw_color_target" => { title = "RAW 输出色域".into(); options = simple(&[("rec2020", "rec2020"), ("auto", "auto · 按内容判定"), ("rec709", "rec709 · 最大兼容")], ""); selected = o.raw_color_target.clone(); }
            "icc_version" => { title = "自动生成 ICC 版本".into(); options = simple(&[("v4", "v4.4"), ("v2", "v2.0 · 兼容旧软件")], ""); selected = o.icc_version.clone(); }
            "metadata_mode" => { title = "元数据处理".into(); options = simple(&[("PreserveAll", "保留全部元数据"), ("StripAll", "删除全部元数据")], ""); selected = o.metadata_mode.clone(); }
            "gainmap_type" => { title = "增益图通道".into(); options = simple(&[("gray", "灰度（体积更小）"), ("rgb", "RGB 多通道")], ""); selected = o.gainmap_type.clone(); }
            "gainmap_metadata" => { title = "GainMap 元数据".into(); options = simple(&[("iso", "ISO 21496-1"), ("xmp", "XMP hdrgm"), ("both", "两者")], ""); selected = o.gainmap_metadata.clone(); }
            "gainmap_base" => { title = "底图色域".into(); options = simple(&[("srgb", "sRGB (SDR)"), ("bt2020", "Rec.2020 (SDR 广色域)")], ""); selected = o.gainmap_base_gamut.clone(); }
            "gainmap_downsample" => { title = "增益图分辨率".into(); options = simple(&[("1", "1× 原始分辨率"), ("2", "1/2 分辨率（推荐）"), ("4", "1/4 分辨率"), ("8", "1/8 分辨率"), ("16", "1/16 分辨率")], ""); selected = o.gainmap_downsample.to_string(); }
            "jxl_noise_mode" => { title = "jxl".into(); options = vec![]; }
            "gm_format" => { title = "合成输出格式".into(); options = simple(&[("jpg", "JPEG · Ultra HDR"), ("avif", "AVIF · tmap"), ("jxl", "JXL · jhgm")], ""); selected = self.gm_format.clone(); }
            "gm_encoder" => {
                title = "GainMap 编码器".into();
                options = match self.gm_format.as_str() {
                    "avif" => simple(&[("libaom-av1", "libaom-av1"), ("libsvtav1", "libsvtav1")], ""),
                    _ => simple(&[("cjpegli", "cjpegli"), ("mjpeg", "FFmpeg mjpeg")], ""),
                };
                selected = self.gm_encoder.clone();
            }
            "gm_metadata" => { title = "GainMap 元数据承载".into(); options = simple(&[("iso", "ISO 21496-1"), ("xmp", "XMP hdrgm"), ("both", "两者")], ""); selected = self.gm_metadata.clone(); }
            "gm_base_gamut" => { title = "底图色域".into(); options = simple(&[("srgb", "sRGB (SDR)"), ("bt2020", "Rec.2020 (SDR)")], ""); selected = self.gm_base_gamut.clone(); }
            "gm_downsample" => { title = "增益图分辨率".into(); options = simple(&[("1", "1x"), ("2", "2x"), ("4", "4x"), ("8", "8x")], ""); selected = self.gm_downsample.to_string(); }
            "priority" => { title = "进程优先级".into(); hint = "传给 FFmpeg 子进程的调度优先级（Windows：Idle / Below Normal / Normal / Above Normal / High）".into(); options = simple(&[("0", "低 · Idle"), ("1", "低于正常"), ("2", "正常"), ("3", "高于正常"), ("4", "高 · High")], ""); selected = self.settings.priority.to_string(); }
            _ => { title = kind.into(); }
        }
        if selected.is_empty() { selected = self.current_value_for(kind); }
        SelectMenu { kind, title, hint, options, selected }
    }

    fn current_value_for(&self, kind: &str) -> String {
        match kind {
            "mode" => self.options.mode.clone(),
            "format" => self.options.format.clone(),
            _ => String::new(),
        }
    }

    pub fn choose(&mut self, kind: &'static str, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let o = &mut self.options;
        let mut refresh_slider = false;
        let mut refresh_quality_input = false;
        match kind {
            "mode" => {
                o.mode = value.into();
                if value == "raw" && !matches!(o.format.as_str(), "dng" | "tiff" | "jpg" | "png" | "avif" | "jxl") { o.set_format("tiff"); refresh_slider = true; refresh_quality_input = true; }
                if value == "animation" && !matches!(o.format.as_str(), "gif" | "webp" | "apng" | "avif" | "jxl" | "webm") { o.set_format("webp"); refresh_slider = true; refresh_quality_input = true; }
            }
            "format" => {
                let fmt = if value == "jpeg" { "jpg" } else { value };
                o.set_format(fmt);
                o.jpeg_replace_source = false;
                refresh_slider = true;
                refresh_quality_input = true;
                if matches!(fmt, "webp" | "avif" | "jxl" | "jpg" | "png" | "tiff" | "apng" | "gif") && o.encoder.is_empty() {
                    o.encoder = model::default_ffmpeg_encoder(fmt).into();
                }
                if self.page == Page::GainMap { /* independent */ }
            }
            "encoder" => match o.format.as_str() {
                "jpg" => o.jpeg_encoder = value.into(),
                "jxl" => {
                    o.jxl_encoder_cjxl = value == "cjxl";
                    if !o.jxl_encoder_cjxl { o.encoder = "libjxl".into(); }
                }
                "avif" => o.encoder = value.into(),
                _ => o.encoder = value.into(),
            },
            "chroma" => o.chroma = value.into(),
            "bit_depth" => o.bit_depth = value.into(),
            "out_matrix" => o.color_out_matrix = value.into(),
            "png_pred" => o.png_pred = value.into(),
            "png_optimizer" => o.png_optimizer = value.into(),
            "jpeg_huffman" => o.jpeg_huffman = value.into(),
            "jpeg_dct" => o.jpeg_dct = value.into(),
            "jpeg_prog" => o.jpeg_progressive = value.parse().unwrap_or(0),
            "cjpegli_chroma" => o.cjpegli_chroma = value.into(),
            "cjpegli_prog" => o.cjpegli_progressive = value.parse().unwrap_or(-1),
            "cjpegli_backend" => o.cjpegli_backend = value.into(),
            "jpeg_entropy_level" => o.jpeg_entropy_level = value.into(),
            "jpeg_entropy_gm_meta" => o.jpeg_entropy_gainmap_metadata = value.into(),
            "webp_preset" => o.webp_preset = value.into(),
            "avif_tune" => o.avif_tune = value.into(),
            "avif_svt_tune" => o.avif_svt_tune = value.into(),
            "avif_aq" => o.avif_aq_mode = value.into(),
            "avif_hw_preset" => {
                o.avif_hw_preset = value.into();
                o.avif_hw_level = match value { "p1" | "veryfast" | "speed" => 1, "p2" | "faster" => 2, "p3" | "fast" => 3, "p4" | "medium" | "balanced" => 4, "p5" | "slow" => 5, "p6" | "slower" => 6, _ => 7 };
            }
            "tiff_compression" => o.tiff_compression = value.into(),
            "dng_compression" => o.dng_compression = value.parse().unwrap_or(1),
            "dng_bit_depth" => o.dng_bit_depth = value.parse().unwrap_or(16),
            "dng_highlight" => o.dng_highlight = value.parse().unwrap_or(1),
            "color_space" => {
                o.color_space = value.into();
                let (p, t, m) = match value {
                    "sRGB" => ("bt709", "iec61966-2-1", "bt709"),
                    "BT.709" => ("bt709", "bt709", "bt709"),
                    "Display P3" => ("smpte432", "iec61966-2-1", "bt709"),
                    "P3 PQ" => ("smpte432", "smpte2084", "bt709"),
                    "BT.2020 PQ" => ("bt2020", "smpte2084", "bt2020nc"),
                    "BT.2020 HLG" => ("bt2020", "arib-std-b67", "bt2020nc"),
                    _ => ("auto", "auto", "auto"),
                };
                o.color_primaries = p.into(); o.color_trc = t.into(); o.color_matrix = m.into();
                if value != "auto" { o.use_advanced_color = true; }
            }
            "color_primaries" => o.color_primaries = value.into(),
            "color_trc" => o.color_trc = value.into(),
            "color_matrix" => o.color_matrix = value.into(),
            "color_range" => o.color_range = value.into(),
            "tone_map" => o.color_tone_map = value.into(),
            "color_engine" => o.color_engine = value.into(),
            "raw_color_target" => o.raw_color_target = value.into(),
            "icc_version" => o.icc_version = value.into(),
            "metadata_mode" => o.metadata_mode = value.into(),
            "gainmap_type" => o.gainmap_type = value.into(),
            "gainmap_metadata" => o.gainmap_metadata = value.into(),
            "gainmap_base" => o.gainmap_base_gamut = value.into(),
            "gainmap_downsample" => o.gainmap_downsample = value.parse().unwrap_or(2),
            "gm_format" => { self.gm_format = value.into(); self.gm_encoder = if value == "avif" { "libaom-av1".into() } else { "cjpegli".into() }; self.gm_metadata = if value == "avif" { "iso".into() } else { "iso".into() }; }
            "gm_encoder" => self.gm_encoder = value.into(),
            "gm_metadata" => self.gm_metadata = value.into(),
            "gm_base_gamut" => self.gm_base_gamut = value.into(),
            "gm_downsample" => self.gm_downsample = value.parse().unwrap_or(2),
            "priority" => {
                self.settings.priority = value.parse().unwrap_or(3);
                self.set_status(StatusKind::Info, self.t("进程优先级已更新；新启动的转换任务生效", "Process priority updated; applies to newly started jobs"));
            }
            _ => {}
        }
        self.options.sync_backend();
        if refresh_slider {
            let q = self.options.quality.clamp(0, 100);
            let _ = self.quality_slider.update(cx, |state, cx| state.set_value(q as f32, window, cx));
        }
        if refresh_quality_input {
            self.set_input("quality", self.options.quality.to_string(), window, cx);
            self.set_input("png_dpi", self.options.png_dpi.to_string(), window, cx);
        }
        self.after_option_change(cx);
    }

    pub fn toggle_option(&mut self, key: &'static str, cx: &mut Context<Self>) {
        let o = &mut self.options;
        match key {
            "use_advanced_color" => o.use_advanced_color = !o.use_advanced_color,
            "lossless" => { if !is_lossless_format(&o.format) && o.jpeg_encoder != "EntropyOnly" { o.lossless = !o.lossless; } }
            "append_png_ext" => o.append_png_ext = !o.append_png_ext,
            "enable_max_dimension" => o.enable_max_dimension = !o.enable_max_dimension,
            "auto_threads" => { o.auto_threads = !o.auto_threads; if o.auto_threads { o.single_thread = false; } }
            "single_thread" => { o.single_thread = !o.single_thread; if o.single_thread { o.auto_threads = false; } }
            "jpeg_entropy_icc" => o.jpeg_entropy_icc = !o.jpeg_entropy_icc,
            "jpeg_entropy_gainmap" => o.jpeg_entropy_gainmap = !o.jpeg_entropy_gainmap,
            "jpeg_replace_source" => {
                if o.format == "jpg" && o.jpeg_encoder == "EntropyOnly" {
                    if o.jpeg_replace_source {
                        o.jpeg_replace_source = false;
                    } else {
                        self.replace_ack = false;
                        self.modal = Some(Modal::ReplaceConfirm);
                        cx.notify();
                        return;
                    }
                }
            }
            "cjpegli_optimize" => o.cjpegli_optimize = !o.cjpegli_optimize,
            "cjpegli_adaptive" => o.cjpegli_adaptive_quant = !o.cjpegli_adaptive_quant,
            "avif_cdef" => o.avif_cdef = !o.avif_cdef,
            "avif_intrabc" => o.avif_intrabc = !o.avif_intrabc,
            "avif_still" => o.avif_still = !o.avif_still,
            "avif_row_mt" => o.avif_row_mt = !o.avif_row_mt,
            "avif_nvenc_spatial_aq" => o.avif_nvenc_spatial_aq = !o.avif_nvenc_spatial_aq,
            "avif_low_power" => o.avif_low_power = !o.avif_low_power,
            "jxl_modular" => o.jxl_modular = !o.jxl_modular,
            "cjxl_progressive" => o.cjxl_progressive = !o.cjxl_progressive,
            "cjxl_auto_photon" => o.cjxl_auto_photon = !o.cjxl_auto_photon,
            "jxl_lossless_jpeg" => o.jxl_lossless_jpeg = !o.jxl_lossless_jpeg,
            "jxl_preserve_ultrahdr" => o.jxl_preserve_ultrahdr = !o.jxl_preserve_ultrahdr,
            "gif_palette" => o.gif_palette = !o.gif_palette,
            "gif_dither" => o.gif_dither = !o.gif_dither,
            "dng_linear" => o.dng_linear = !o.dng_linear,
            "dng_lens" => o.dng_lens = !o.dng_lens,
            "strip_gps" => o.strip_gps = !o.strip_gps,
            "strip_time" => o.strip_time = !o.strip_time,
            "strip_camera" => o.strip_camera = !o.strip_camera,
            "strip_all_exif" => o.strip_all_exif = !o.strip_all_exif,
            "strip_xmp" => o.strip_xmp = !o.strip_xmp,
            "thumbnail" => o.thumbnail = !o.thumbnail,
            "color_gamut_map" => o.color_gamut_map = !o.color_gamut_map,
            "gainmap_enable" => o.gainmap_enable = !o.gainmap_enable,
            "gainmap_follow_main" => o.gainmap_follow_main = !o.gainmap_follow_main,
            "allow_overwrite" => o.allow_overwrite = !o.allow_overwrite,
            "preserve_structure" => self.settings.preserve_structure = !self.settings.preserve_structure,
            "keep_awake" => self.settings.keep_awake = !self.settings.keep_awake,
            "auto_use_simd" => self.settings.auto_use_simd = !self.settings.auto_use_simd,
            "close_to_tray" => {
                self.settings.close_to_tray = !self.settings.close_to_tray;
                self.close_to_tray_flag.store(self.settings.close_to_tray, Ordering::SeqCst);
            }
            "gm_multichannel" => self.gm_multichannel = !self.gm_multichannel,
            _ => {}
        }
        self.after_option_change(cx);
    }

    pub fn tick(&mut self, cx: &mut Context<Self>) {
        if let Some(rx) = &self.tray_rx {
            let actions: Vec<TrayAction> = rx.try_iter().collect();
            for action in actions {
                match action {
                    TrayAction::TogglePause => self.pause_queue(cx),
                }
            }
        }
        if self.running.is_empty() { return; }
        let mut notify = false;
        let now = Instant::now();
        let running = std::mem::take(&mut self.running);
        let mut keep: Vec<RunningJob> = Vec::new();
        let mut finished: Vec<(u64, Result<(), String>)> = vec![];
        for mut r in running {
            let Some(jidx) = self.queue.iter().position(|j| j.id == r.job_id) else { continue };
            let mut done: Option<Result<(), String>> = None;
            loop {
                match r.rx.try_recv() {
                    Ok(JobEvent::Log(line)) => {
                        if let Some(job) = self.queue.get_mut(jidx) {
                            job.log.push_back(line);
                            while job.log.len() > 5000 { job.log.pop_front(); }
                            if job.command.is_empty() && job.log.front().is_some_and(|l| l.starts_with("$ ")) {
                                job.command = job.log.front().cloned().unwrap_or_default().trim_start_matches("$ ").to_string();
                            }
                        }
                        notify = true;
                    }
                    Ok(JobEvent::Command(cmd)) => {
                        if let Some(job) = self.queue.get_mut(jidx) { job.command = cmd; }
                        notify = true;
                    }
                    Ok(JobEvent::Info(info)) => {
                        if let Some(job) = self.queue.get_mut(jidx) { job.duration = info.duration; job.probe = Some(info); }
                        notify = true;
                    }
                    Ok(JobEvent::Progress { percent, out_time, speed, duration }) => {
                        if let Some(job) = self.queue.get_mut(jidx) {
                            if let Some(p) = percent { job.progress = p; }
                            job.out_time = out_time;
                            if duration > 0.0 { job.duration = duration; }
                            if !speed.is_empty() { job.speed = speed; }
                            job.elapsed_ms = now.duration_since(r.started).as_millis();
                        }
                    }
                    Ok(JobEvent::Done(result)) => { done = Some(result); break; }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        if done.is_none() { done = Some(Err("转换线程意外结束".into())); }
                        break;
                    }
                }
            }
            if let Some(job) = self.queue.get_mut(jidx) {
                job.elapsed_ms = now.duration_since(r.started).as_millis();
            }
            if let Some(result) = done {
                finished.push((r.job_id, result));
            } else {
                keep.push(r);
            }
        }
        self.running = keep;
        for (job_id, result) in finished {
            if let Some(job) = self.queue.iter_mut().find(|j| j.id == job_id) {
                match result {
                    Ok(()) => {
                        job.state = JobState::Done;
                        job.progress = 100.0;
                    }
                    Err(e) => {
                        if e.contains("已取消") {
                            job.state = JobState::Cancelled;
                        } else {
                            job.state = JobState::Failed;
                            job.error = e.clone();
                        }
                        job.log.push_back(if e.contains("已取消") { "已取消".into() } else { format!("❌ {e}") });
                    }
                }
            }
            notify = true;
        }
        if self.running.is_empty() && !self.queue.iter().any(|j| j.state == JobState::Pending || j.state == JobState::Running) && !self.queue.is_empty() {
            let done = self.queue.iter().filter(|j| j.state == JobState::Done).count();
            let failed = self.queue.iter().filter(|j| j.state == JobState::Failed).count();
            let cancelled = self.queue.iter().filter(|j| j.state == JobState::Cancelled).count();
            if !self.status.starts_with("队列") || self.status_kind != StatusKind::Error {
                if failed > 0 {
                    self.set_status(StatusKind::Error, format!("队列完成：成功 {done}，失败 {failed}，取消 {cancelled}"));
                } else {
                    self.set_status(StatusKind::Success, format!("队列完成：成功 {done}，取消 {cancelled}"));
                }
            }
            self.paused = false;
        }
        if !self.paused && !self.sync_pending_active() {
            self.dispatch(cx);
        }
        if notify { cx.notify(); }
    }

    fn sync_pending_active(&self) -> bool {
        // helper prevents dispatching while the queue is full; always false
        false
    }

    pub fn dispatch(&mut self, cx: &mut Context<Self>) {
        if self.paused { return; }
        let limit = self.settings.concurrency.clamp(1, 128) as usize;
        let mut launched = false;
        while self.running.len() < limit {
            let Some(idx) = self.queue.iter().position(|j| j.state == JobState::Pending) else { break };
            self.sync_pending();
            let job = &mut self.queue[idx];
            job.state = JobState::Running;
            job.progress = 0.0;
            job.elapsed_ms = 0;
            job.log.clear();
            job.error.clear();
            job.out_time = 0.0;
            if self.selected_job.is_none() { self.selected_job = Some(idx); }
            let (tx, rx) = mpsc::channel();
            let cancel = engine::cancel_flag();
            let replace_source = job.options.format == "jpg" && job.options.jpeg_encoder == "EntropyOnly" && job.options.jpeg_replace_source;
            let handle = engine::spawn_worker(self.settings.clone(), job.input.clone(), job.output.clone(), job.base_dir.clone(), job.options.clone(), replace_source, cancel.clone(), tx);
            self.running.push(RunningJob { job_id: job.id, rx, cancel, started: Instant::now(), _handle: handle });
            launched = true;
        }
        if launched { cx.notify(); }
    }

    pub fn start_queue(&mut self, cx: &mut Context<Self>) {
        self.sync_pending();
        if self.queue.iter().all(|j| j.state != JobState::Pending) && self.running.is_empty() {
            let any_done = self.queue.iter().any(|j| matches!(j.state, JobState::Done | JobState::Failed | JobState::Cancelled));
            if any_done {
                // restart finished jobs as a fresh batch (same inputs/options)
                self.sync_pending();
                for j in &mut self.queue {
                    if matches!(j.state, JobState::Done | JobState::Failed | JobState::Cancelled) {
                        j.state = JobState::Pending; j.progress = 0.0; j.error.clear(); j.log.clear();
                    }
                }
            }
        }
        self.paused = false;
        self.dispatch(cx);
        if self.running.is_empty() && self.queue.is_empty() {
            self.set_status(StatusKind::Warning, self.t("队列为空 — 请先添加图片文件或文件夹", "Queue is empty — add files or a folder first"));
        }
        cx.notify();
    }

    pub fn pause_queue(&mut self, cx: &mut Context<Self>) {
        self.paused = !self.paused;
        if !self.paused { self.dispatch(cx); }
        self.set_status(if self.paused { StatusKind::Info } else { StatusKind::Success },
            if self.paused { self.t("已暂停派发：运行中的任务会继续完成", "Dispatch paused: running jobs continue") } else { self.t("继续派发队列", "Queue dispatch resumed") });
        cx.notify();
    }

    pub fn stop_queue(&mut self, cx: &mut Context<Self>) {
        self.paused = true;
        if self.running.is_empty() {
            for j in &mut self.queue { if j.state == JobState::Pending { j.state = JobState::Cancelled; } }
        }
        for r in &self.running { r.cancel.store(true, Ordering::Relaxed); }
        self.set_status(StatusKind::Warning, self.t("正在停止全部任务…", "Stopping all running jobs…"));
        cx.notify();
    }

    pub fn add_files_click(&mut self, folder: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mut dialog = rfd::AsyncFileDialog::new().set_title(self.t("添加图片 / 视频", "Add images / videos"));
        let start = if self.settings.last_open_dir.is_empty() { None } else { Some(PathBuf::from(&self.settings.last_open_dir)) };
        if let Some(dir) = start { dialog = dialog.set_directory(dir); }
        if folder {
            dialogs::folder(dialog, window, cx, |this, path, window, cx| this.add_paths(vec![path], window, cx));
        } else {
            dialog = dialog.add_filter(self.t("图片与视频", "Images and videos"), &["*"]);
            dialogs::files(dialog, window, cx, |this, paths, window, cx| this.add_paths(paths, window, cx));
        }
    }

    pub fn add_paths(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let _ = window;
        let mode = self.options.mode.clone();
        let mut collected: Vec<(PathBuf, Option<PathBuf>)> = vec![];
        for p in paths {
            if p.is_dir() {
                if let Some(parent) = p.parent() { self.settings.last_open_dir = parent.to_string_lossy().to_string(); }
                let root = p.clone();
                collect_dir(&p, &self.settings, &mode, &root, &mut collected);
            } else if p.is_file() {
                if let Some(parent) = p.parent() { self.settings.last_open_dir = parent.to_string_lossy().to_string(); }
                collected.push((p, None));
            }
        }
        let before = self.queue.len();
        for (input, base_dir) in collected {
            if self.queue.iter().any(|j| j.input == input && matches!(j.state, JobState::Pending | JobState::Running)) { continue; }
            let mut options = self.options.clone();
            if options.jpeg_encoder == "EntropyOnly" && options.format == "jpg" && !options.jpeg_replace_source {
                // output defaults to .jpg; keep
            }
            let output = if options.format == "jpg" && options.jpeg_encoder == "EntropyOnly" && options.jpeg_replace_source {
                input.clone()
            } else {
                engine::output_path(&input, &self.settings, &options, base_dir.as_deref())
            };
            options.mode = self.options.mode.clone();
            let id = self.next_id; self.next_id += 1;
            let job = Job {
                id, input, output, base_dir, options, state: JobState::Pending, progress: 0.0, out_time: 0.0,
                duration: 0.0, speed: String::new(), elapsed_ms: 0, probe: None, log: VecDeque::new(),
                command: String::new(), warnings: vec![], error: String::new(),
            };
            self.queue.push(job);
        }
        let added = self.queue.len() - before;
        if added > 0 {
            if self.selected_job.is_none() { self.selected_job = Some(before); }
            self.work_tab = WorkTab::Details;
            let msg = format!("已添加 {added} 个文件到队列 · 格式 {}", model::format_label(&self.options.format));
            self.set_status(StatusKind::Success, msg);
        } else if before == 0 && self.queue.is_empty() {
            self.set_status(StatusKind::Warning, self.t("没有匹配当前模式与格式筛选的文件（检查「设置 → 格式筛选」）", "No files matched the current mode and format filter"));
        } else if added == 0 {
            self.set_status(StatusKind::Info, self.t("所选文件已在队列中", "All selected files are already queued"));
        }
        self.sync_pending();
        cx.notify();
    }

    pub fn refresh_tools(&mut self, manual: bool, cx: &mut Context<Self>) {
        let settings = self.settings.clone();
        self.tools_checked = false;
        self.status = if manual { self.t("正在重新检测外部工具…", "Re-detecting external tools…").into() } else { self.status.clone() };
        cx.spawn(async move |this, cx| {
            let tools = cx.background_executor().spawn(async move { tools::detect_all(&settings) }).await;
            let _ = this.update(cx, |this, cx| {
                this.tools = tools;
                this.tools_checked = true;
                let ok = this.tools.iter().filter(|t| t.available).count();
                if manual {
                    this.set_status(if ok >= 2 { StatusKind::Success } else { StatusKind::Warning }, format!("工具检测完成：{ok} / {} 可用", this.tools.len()));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn save_settings(&mut self, cx: &mut Context<Self>) {
        self.settings.param_section = self.param_tab;
        self.settings.window_w = self.settings.window_w.clamp(1120.0, 3840.0);
        self.settings.window_h = self.settings.window_h.clamp(700.0, 2160.0);
        self.settings.save();
        self.set_status(StatusKind::Success, self.t("设置已保存到程序同目录", "Settings saved next to the executable"));
        cx.notify();
    }

    fn title_bar(&self, window: &Window, _cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        static ICON: std::sync::OnceLock<Arc<Image>> = std::sync::OnceLock::new();
        let icon = ICON.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../assets/icon.png").to_vec())));
        let zh = !self.settings.is_english();
        let mut controls = div().flex().flex_row().items_center();
        for (id, area, glyph, close) in [
            ("title-min", WindowControlArea::Min, "\u{e921}", false),
            ("title-max", WindowControlArea::Max, if window.is_maximized() { "\u{e923}" } else { "\u{e922}" }, false),
            ("title-close", WindowControlArea::Close, "\u{e8bb}", true),
        ] {
            controls = controls.child(
                div().id(id).window_control_area(area).flex().justify_center().items_center().w(px(44.)).h(px(34.)).rounded(px(6.))
                    .font_family("Segoe Fluent Icons").text_size(px(11.)).text_color(rgb(p.sub))
                    .hover(move |s| s.bg(rgb(if close { 0xc42b1c } else { p.card_hi })).text_color(rgb(0xffffff)))
                    .child(glyph),
            );
        }
        div().h(px(44.)).flex_shrink_0().flex().flex_row().items_center().bg(rgb(p.nav)).border_b_1().border_color(rgb(p.border)).pl(px(10.))
            .child(
                div().id("title-drag").window_control_area(WindowControlArea::Drag).flex().flex_row().items_center().flex_1().min_w_0().h_full().gap(px(8.))
                    .child(img(icon.clone()).size(px(20.)).rounded(px(5.)))
                    .child(bold(APP_TITLE, p.text, 13.5))
                    .child(badge("GPUI", p.accent, p.accent_soft))
                    .child(div().w(px(1.)).h(px(14.)).bg(rgb(p.border)).mx(px(2.)))
                    .child(text(self.page.title(zh), p.sub, 12.5))
                    .child(div().flex_1())
                    .when(self.running.len() > 0, |d| {
                        d.child(div().flex().flex_row().items_center().gap(px(6.)).mr(px(10.))
                            .child(dot(p.success, 7.))
                            .child(text(format!("{} · {} / {}", self.t("转换中", "Running"), self.running.len(), self.queue.len()), p.sub, 11.5)))
                    }),
            )
            .child(controls)
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let ffmpeg_ok = self.settings.tool("ffmpeg").is_some();
        let pending = self.queue.iter().filter(|j| j.state == JobState::Pending).count();
        let running = self.running.len();
        let done = self.queue.iter().filter(|j| j.state == JobState::Done).count();
        let mut nav_col = col().gap(px(3.));
        let mut add_item = |nav_col: Div, label: &'static str, page: Page, glyph: &'static str| -> Div {
            let active = self.page == page;
            nav_col.child(
                div().id(SharedString::from(format!("nav-{label}"))).flex().flex_row().items_center().gap(px(9.)).h(px(36.)).px(px(10.)).rounded(px(8.)).cursor_pointer()
                    .when(active, |d| d.bg(rgb(p.accent_soft)).text_color(rgb(p.accent)))
                    .when(!active, |d| d.text_color(rgb(p.sub)).hover(|s| s.bg(rgb(p.card_hi)).text_color(rgb(p.text))))
                    .child(div().w(px(16.)).flex().justify_center().font_family("Segoe UI Symbol").text_size(px(13.)).child(glyph))
                    .child(div().text_size(px(13.)).font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }).child(label))
                    .when(page == Page::Workbench && (pending + running) > 0, |d| {
                        d.child(div().flex_1()).child(badge(format!("{}", pending + running), p.accent, p.accent_soft))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.page = page; this.select_open = None; this.modal = None;
                        cx.notify();
                    })),
            )
        };
        let work = self.t("转换", "CONVERT");
        let res = self.t("资源", "ASSETS");
        let sys = self.t("系统", "SYSTEM");
        nav_col = nav_col
            .child(div().px(px(10.)).pt(px(4.)).pb(px(5.)).text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(p.faint)).child(work))
            .child(add_item(div().flex().flex_col().gap(px(3.)), if zh { "工作台" } else { "Workbench" }, Page::Workbench, "◆"))
            .child(add_item(div().flex().flex_col().gap(px(3.)), if zh { "转换参数" } else { "Parameters" }, Page::Parameters, "☰"))
            .child(add_item(div().flex().flex_col().gap(px(3.)), if zh { "预设库" } else { "Presets" }, Page::Presets, "✦"))
            .child(div().h(px(1.)).bg(rgb(p.border)).my(px(10.)).mx(px(6.)))
            .child(div().px(px(10.)).pb(px(5.)).text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(p.faint)).child(res))
            .child(add_item(div().flex().flex_col().gap(px(3.)), if zh { "元数据" } else { "Metadata" }, Page::Metadata, "▤"))
            .child(add_item(div().flex().flex_col().gap(px(3.)), if zh { "GainMap 合成" } else { "GainMap Compose" }, Page::GainMap, "◐"))
            .child(div().h(px(1.)).bg(rgb(p.border)).my(px(10.)).mx(px(6.)))
            .child(div().px(px(10.)).pb(px(5.)).text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(p.faint)).child(sys))
            .child(add_item(div().flex().flex_col().gap(px(3.)), if zh { "设置" } else { "Settings" }, Page::Settings, "⚙"));

        let mut nav = col().w(px(204.)).flex_shrink_0().h_full().bg(rgb(p.nav)).border_r_1().border_color(rgb(p.border)).p(px(12.));
        nav = nav.child(div().flex().flex_row().items_center().gap(px(9.)).px(px(8.)).py(px(10.)).mb(px(8.))
            .child(div().size(px(32.)).flex().items_center().justify_center().rounded(px(9.)).bg(rgb(p.accent)).text_color(rgb(p.on_accent)).font_weight(FontWeight::BOLD).text_size(px(15.)).child("图"))
            .child(col().gap(px(0.)).child(bold("PictureUI", p.text, 14.)).child(micro("GPUI Edition · 1.7", p))));
        nav = nav.child(nav_col).child(div().flex_1());
        // FFmpeg status + queue summary card
        nav = nav.child(
            div().flex().flex_col().gap(px(6.)).p(px(10.)).mb(px(8.)).rounded(px(10.)).bg(rgb(p.card)).border_1().border_color(rgb(p.border))
                .child(div().flex().flex_row().items_center().gap(px(7.))
                    .child(dot(if ffmpeg_ok { p.success } else { p.danger }, 8.))
                    .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(p.text)).child(if ffmpeg_ok { self.t("FFmpeg 就绪", "FFmpeg ready") } else { self.t("FFmpeg 未找到", "FFmpeg missing") })))
                .child(micro(self.settings.ffmpeg().file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), p))
                .child(div().h(px(1.)).bg(rgb(p.border)))
                .child(div().flex().flex_row().items_center().gap(px(10.))
                    .child(text(format!("{}", running + pending), p.text, 16.)).child(micro(self.t("待处理", "queued"), p))
                    .child(div().w(px(1.)).h(px(16.)).bg(rgb(p.border)))
                    .child(text(format!("{done}"), p.success, 16.)).child(micro(self.t("已完成", "done"), p)))
                .when(self.queue.is_empty(), |d| d.child(micro(self.t("添加文件后显示队列进度", "Queue progress appears here"), p))),
        );
        let theme_label = if self.settings.light() { self.t("切换到深色主题", "Switch to dark theme") } else { self.t("切换到浅色主题", "Switch to light theme") };
        nav = nav.child(
            div().id("sidebar-theme").flex().flex_row().items_center().justify_center().gap(px(6.)).h(px(30.)).rounded(px(8.)).cursor_pointer().text_color(rgb(p.sub))
                .hover(|s| s.bg(rgb(p.card_hi)).text_color(rgb(p.text))).text_size(px(12.))
                .child(if self.settings.light() { "☾" } else { "☀" }).child(theme_label)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.theme = if this.settings.light() { "dark".into() } else { "light".into() };
                    gpui_component::Theme::change(if this.settings.light() { gpui_component::ThemeMode::Light } else { gpui_component::ThemeMode::Dark }, None, cx);
                    this.settings.save();
                    cx.notify();
                })),
        );
        nav
    }

    fn status_bar(&self, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let (fg, bg) = match self.status_kind {
            StatusKind::Info => (p.sub, p.card),
            StatusKind::Success => (p.success, p.card),
            StatusKind::Warning => (p.warn, p.card),
            StatusKind::Error => (p.danger, p.card),
        };
        row().h(px(30.)).flex_shrink_0().px(px(14.)).gap(px(8.)).bg(rgb(bg)).border_t_1().border_color(rgb(p.border)).text_size(px(11.5))
            .child(dot(fg, 6.))
            .child(div().flex_1().min_w_0().truncate().text_color(rgb(if self.status.is_empty() { p.faint } else { fg })).child(if self.status.is_empty() { self.t("就绪 · 拖入文件或点击「添加文件」开始", "Ready · drop files or click Add files").to_string() } else { self.status.clone() }))
            .child(text(format!("{} {}", self.t("队列", "Queue"), self.queue.len()), p.faint, 11.))
            .child(div().w(px(1.)).h(px(11.)).bg(rgb(p.border)))
            .child(text(format!("GPUI {} · {}", APP_VERSION, if zh { "原版 v1.6.0 功能重构" } else { "rewrite of v1.6.0" }), p.faint, 11.))
            .when(!self.status.is_empty(), |d| d.child(
                div().id("status-close").cursor_pointer().px(px(5.)).text_color(rgb(p.faint)).hover(|s| s.text_color(rgb(p.text))).child("×")
                    .on_click(cx.listener(|this, _, _, cx| { this.status.clear(); cx.notify(); }))
            ))
    }

    fn scroll_bar(handle: &ScrollHandle) -> impl IntoElement {
        use gpui_component::scroll::Scrollbar;
        Scrollbar::vertical(handle).mode(ScrollbarMode::Always).styles(|s| {
            s.track(|t| t.width(px(8.)).bg(gpui::Hsla::from(rgba(0x80808014))))
                .thumb(|t| t.width(px(8.)).inset(px(1.)).radius(px(4.)).bg(gpui::Hsla::from(rgba(0x80808066))))
                .thumb_hover(|t| t.width(px(8.)).bg(gpui::Hsla::from(rgba(0x808080a0))))
        })
    }

    fn overlay(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.pal();
        let zh = !self.settings.is_english();
        if let Some(menu) = self.select_open.clone() {
            let kind = menu.kind;
            let mut list = col().gap(px(3.));
            for opt in &menu.options {
                let selected = opt.value == menu.selected;
                let value = opt.value.clone();
                let label = opt.label.clone();
                let hint = opt.hint.clone();
                list = list.child(
                    div().id(SharedString::from(format!("sel-opt-{}", opt.value))).flex().flex_row().items_center().gap(px(10.)).px(px(12.)).py(px(9.)).rounded(px(8.)).cursor_pointer()
                        .when(selected, |d| d.bg(rgb(p.accent_soft)))
                        .when(!selected, |d| d.hover(|s| s.bg(rgb(p.card_hi))))
                        .child(div().w(px(16.)).text_color(rgb(p.accent)).child(if selected { "✓" } else { "" }))
                        .child(col().flex_1().gap(px(1.)).child(div().text_size(px(13.)).text_color(rgb(if selected { p.accent } else { p.text })).child(label)).when(!hint.is_empty(), |d| d.child(micro(hint, p))))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.select_open = None;
                            this.choose(kind, &value, window, cx);
                            cx.notify();
                        })),
                );
            }
            let panel = col().w(px(500.)).max_h(px(600.)).bg(rgb(p.card)).rounded(px(14.)).border_1().border_color(rgb(p.border_hi)).overflow_hidden()
                .child(row().flex_shrink_0().px(px(18.)).py(px(14.)).gap(px(10.)).border_b_1().border_color(rgb(p.border))
                    .child(col().flex_1().gap(px(2.)).child(bold(menu.title.clone(), p.text, 15.)).when(!menu.hint.is_empty(), |d| d.child(hint(menu.hint.clone(), p))))
                    .child(div().id("sel-close").cursor_pointer().text_size(px(18.)).text_color(rgb(p.sub)).hover(|s| s.text_color(rgb(p.text))).child("×")
                        .on_click(cx.listener(|this, _, _, cx| { this.select_open = None; cx.notify(); }))))
                .child(div().id("sel-list").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().p(px(8.)).child(list));
            return Some(
                div().absolute().inset_0().flex().flex_col().items_center().justify_start().pt(px(86.))
                    .child(div().id("sel-backdrop").absolute().inset_0().bg(rgba(0x00000070)).on_click(cx.listener(|this, _, _, cx| { this.select_open = None; cx.notify(); })))
                    .child(div().relative().child(panel)).into_any_element(),
            );
        }
        match self.modal {
            Some(Modal::ReplaceConfirm) => {
                let checked = self.replace_ack;
                let body = "此操作会用优化后的 JPEG 覆盖源文件，不生成独立输出文件。\n\n· 仅当源文件与候选中每张 JPEG 解码后的像素一致时才会替换（本构建校验像素哈希）。\n· 替换使用同目录临时文件与原子替换；失败会保留源文件。\n· 成功后不保留备份，源文件不可恢复；输出目录已禁用。\n· 请先自行备份原图，并确认文件不是只读、符号链接或被其他程序占用。\n\n确认后，输出目录与该任务原有的输出路径会被忽略。";
                let panel = col().w(px(560.)).bg(rgb(p.card)).rounded(px(14.)).border_1().border_color(rgb(p.border_hi)).p(px(22.)).gap(px(14.))
                    .child(bold(self.t("替换源文件 — 风险确认", "Replace source file — risk confirmation"), p.danger, 18.))
                    .child(hint(body, p).text_size(px(12.5)).line_height(px(20.)))
                    .child(div().id("replace-ack").flex().flex_row().items_center().gap(px(8.)).cursor_pointer()
                        .child(checkbox_box(checked, p))
                        .child(text(self.t("我已阅读以上内容并自行备份了原图", "I have read this warning and backed up the originals"), p.text, 12.5))
                        .on_click(cx.listener(|this, _, _, cx| { this.replace_ack = !this.replace_ack; cx.notify(); })))
                    .child(row().justify_end().gap(px(10.))
                        .child(self.btn("replace-cancel", self.t("取消", "Cancel"), BtnKind::Ghost, true, cx, |s, _, cx| { s.modal = None; s.replace_ack = false; cx.notify(); }))
                        .child(self.btn("replace-ok", self.t("确认替换源文件", "Replace source files"), BtnKind::Danger, checked, cx, |s, _, cx| {
                            if s.replace_ack {
                                s.options.jpeg_replace_source = true;
                                s.options.allow_overwrite = true;
                                s.modal = None;
                                s.sync_pending();
                                s.set_status(StatusKind::Warning, s.t("已启用「替换源文件」：仅熵编码的 JPEG 任务会覆盖原图", "Replace-source enabled for entropy-only JPEG jobs"));
                            }
                            cx.notify();
                        })));
                return Some(self.modal_frame(panel, cx));
            }
            Some(Modal::SavePreset) => {
                let name = self.input_value("preset_name", cx);
                let err = self.preset_name_error.clone();
                let panel = col().w(px(500.)).bg(rgb(p.card)).rounded(px(14.)).border_1().border_color(rgb(p.border_hi)).p(px(22.)).gap(px(12.))
                    .child(bold(self.t("保存当前参数为预设", "Save current parameters as a preset"), p.text, 17.))
                    .child(hint(self.t("预设将保存到程序同目录的 presets 文件夹，可在「预设库」中应用、导出或删除。", "Presets are stored in the presets folder next to the executable."), p))
                    .child(self.field_surface(&self.inputs["preset_name"], cx))
                    .when(!err.is_empty(), |d| d.child(text(err, p.danger, 12.)))
                    .child(row().justify_end().gap(px(10.))
                        .child(self.btn("save-preset-cancel", self.t("取消", "Cancel"), BtnKind::Ghost, true, cx, |s, _, cx| { s.modal = None; cx.notify(); }))
                        .child(self.btn("save-preset-ok", self.t("保存预设", "Save preset"), BtnKind::Primary, true, cx, |s, w, cx| s.confirm_save_preset(w, cx))));
                return Some(self.modal_frame(panel, cx));
            }
            Some(Modal::FormatFilter) => {
                let mut list = col().gap(px(4.));
                let enabled = self.settings.enabled_formats.clone();
                for (name, exts) in FORMAT_GROUPS {
                    let on = enabled.iter().any(|n| n == name);
                    let name_static: &'static str = name;
                    list = list.child(
                        div().id(SharedString::from(format!("fmt-filter-{name_static}"))).flex().flex_row().items_center().gap(px(10.)).px(px(10.)).py(px(7.)).rounded(px(7.)).cursor_pointer()
                            .hover(|s| s.bg(rgb(p.card_hi)))
                            .child(checkbox_box(on, p))
                            .child(div().flex_1().text_size(px(13.)).text_color(rgb(p.text)).child(name_static))
                            .child(micro(exts.iter().map(|e| format!(".{e}")).collect::<Vec<_>>().join("  "), p))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(pos) = this.settings.enabled_formats.iter().position(|n| n == name_static) {
                                    this.settings.enabled_formats.remove(pos);
                                } else {
                                    this.settings.enabled_formats.push(name_static.to_string());
                                }
                                cx.notify();
                            })),
                    );
                }
                let panel = col().w(px(620.)).max_h(px(680.)).bg(rgb(p.card)).rounded(px(14.)).border_1().border_color(rgb(p.border_hi)).overflow_hidden()
                    .child(row().flex_shrink_0().px(px(20.)).py(px(14.)).border_b_1().border_color(rgb(p.border))
                        .child(col().flex_1().gap(px(2.)).child(bold(self.t("格式筛选", "Format filter"), p.text, 16.)).child(hint(self.t("勾选允许扫描的输入格式。仅影响文件夹扫描；手动选择的单个文件始终接受。", "Formats allowed when scanning folders. Explicitly selected files are always accepted."), p)))
                        .child(div().id("ff-close").cursor_pointer().px(px(8.)).text_size(px(18.)).text_color(rgb(p.sub)).hover(|s| s.text_color(rgb(p.text))).child("×")
                            .on_click(cx.listener(|this, _, _, cx| { this.modal = None; cx.notify(); }))))
                    .child(div().id("ff-list").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().p(px(12.)).child(list))
                    .child(row().flex_shrink_0().gap(px(8.)).px(px(16.)).py(px(12.)).border_t_1().border_color(rgb(p.border)).justify_end()
                        .child(self.btn("ff-all", self.t("全选", "Select all"), BtnKind::Ghost, true, cx, |s, _, cx| {
                            s.settings.enabled_formats = FORMAT_GROUPS.iter().map(|(n, _)| (*n).to_string()).collect(); cx.notify();
                        }))
                        .child(self.btn("ff-none", self.t("全不选", "Clear"), BtnKind::Ghost, true, cx, |s, _, cx| { s.settings.enabled_formats.clear(); cx.notify(); }))
                        .child(self.btn("ff-ok", self.t("完成", "Done"), BtnKind::Primary, true, cx, |s, _, cx| { s.modal = None; s.settings.save(); cx.notify(); })));
                return Some(self.modal_frame(panel, cx));
            }
            _ => {}
        }
        None
    }

    fn modal_frame(&self, panel: Div, cx: &mut Context<Self>) -> AnyElement {
        div().absolute().inset_0().flex().flex_col().items_center().justify_center()
            .child(div().absolute().inset_0().bg(rgba(0x00000090)))
            .child(div().relative().child(panel))
            .into_any_element()
    }

    pub fn input_value(&self, key: &'static str, cx: &Context<Self>) -> String {
        self.inputs.get(key).map(|e| e.read(cx).value().to_string()).unwrap_or_default()
    }
}

impl Render for PictureUi {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.pal();
        let page: Div = match self.page {
            Page::Workbench => self.workbench_page(cx),
            Page::Parameters => self.params_page(cx),
            Page::Presets => self.presets_page(cx),
            Page::Metadata => self.metadata_page(window, cx),
            Page::GainMap => self.gainmap_page(window, cx),
            Page::Settings => self.settings_page(cx),
        };
        let overlay = self.overlay(cx);
        let font_family = if self.settings.is_english() { "Segoe UI" } else { "Microsoft YaHei UI" };
        div()
            .size_full().flex().flex_col().relative().overflow_hidden()
            .bg(rgb(p.bg)).text_color(rgb(p.text))
            .font(gpui::Font {
                fallbacks: Some(gpui::FontFallbacks(Arc::new(vec!["Microsoft YaHei UI".into(), "Segoe UI".into(), "Segoe UI Symbol".into(), "Segoe Fluent Icons".into()]))),
                ..gpui::font(font_family)
            })
            .text_size(px(13.)).line_height(px(20.))
            .child(self.title_bar(window, cx))
            .child(
                div().flex().flex_row().items_stretch().flex_1().min_h_0()
                    .child(self.sidebar(cx))
                    .child(
                        div().flex().flex_col().flex_1().min_w_0().min_h_0().relative()
                            .child(div().flex().flex_1().min_h_0().min_w_0().relative().overflow_hidden().child(page))
                            .child(self.status_bar(cx)),
                    ),
            )
            .children(overlay)
    }
}

impl Drop for PictureUi {
    fn drop(&mut self) {
        self.settings.param_section = self.param_tab;
        self.settings.save();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind { Primary, Secondary, Ghost, Danger, Success }

impl PictureUi {
    pub fn btn<F>(&self, id: impl Into<gpui::ElementId>, label: impl Into<SharedString>, kind: BtnKind, enabled: bool, cx: &mut Context<Self>, action: F) -> Stateful<Div>
    where F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static {
        let p = self.pal();
        let (bg, fg, border) = match kind {
            BtnKind::Primary => (Some(p.accent), p.on_accent, None),
            BtnKind::Danger => (Some(p.danger), 0xffffff, None),
            BtnKind::Success => (Some(if p.light { p.success } else { 0x1f7a4d }), 0xffffff, None),
            BtnKind::Secondary => (Some(p.card_hi), p.text, Some(p.border_hi)),
            BtnKind::Ghost => (None, p.sub, Some(p.border)),
        };
        let mut d = div().id(id).flex().flex_row().flex_shrink_0().items_center().justify_center().gap(px(5.)).h(px(30.)).px(px(11.)).rounded(px(8.))
            .text_size(px(12.5)).whitespace_nowrap().font_weight(if matches!(kind, BtnKind::Primary | BtnKind::Danger | BtnKind::Success) { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
            .text_color(rgb(if enabled { fg } else { p.faint }));
        if let Some(c) = bg { d = d.bg(rgb(if enabled { c } else { p.chip })); }
        if let Some(c) = border { d = d.border_1().border_color(rgb(c)); }
        if enabled {
            d = d.cursor_pointer().hover(move |s| {
                match kind {
                    BtnKind::Primary => s.bg(rgb(if p.light { 0x1d4fd7 } else { 0x74acff })),
                    BtnKind::Danger => s.bg(rgb(0xd64545)),
                    BtnKind::Success => s.bg(rgb(if p.light { 0x136832 } else { 0x289460 })),
                    BtnKind::Secondary => s.bg(rgb(p.border)).border_color(rgb(p.accent)),
                    BtnKind::Ghost => s.bg(rgb(p.card_hi)).text_color(rgb(p.text)),
                }
            }).on_click(cx.listener(move |this, _, window, cx| {
                action(this, window, cx);
                cx.notify();
            }));
        }
        d.child(label.into())
    }

    pub fn btn_s<F>(&self, id: impl Into<gpui::ElementId>, label: impl Into<SharedString>, kind: BtnKind, enabled: bool, cx: &mut Context<Self>, action: F) -> Stateful<Div>
    where F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static {
        let d = self.btn(id, label, kind, enabled, cx, action);
        d.h(px(26.)).px(px(9.)).text_size(px(12.))
    }

    pub fn field_surface(&self, input: &Entity<InputState>, cx: &Context<Self>) -> Div {
        let p = self.pal();
        div().flex().flex_row().items_center().flex_1().min_w_0().h(px(32.)).px(px(9.)).rounded(px(8.)).bg(rgb(p.field)).border_1().border_color(rgb(p.border))
            .child(div().flex_1().min_w_0().child(Input::new(input).appearance(false).text_size(px(12.5))))
    }

    pub fn toggle_switch(&self, id: impl Into<gpui::ElementId>, on: bool, cx: &mut Context<Self>, action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> impl IntoElement {
        let p = self.pal();
        div().id(id).flex().items_center().w(px(38.)).h(px(21.)).rounded_full().p(px(2.)).flex_shrink_0().cursor_pointer()
            .when(on, |d| d.bg(rgb(p.accent)).justify_end()).when(!on, |d| d.bg(rgb(p.chip)).justify_start())
            .child(div().size(px(17.)).rounded_full().bg(rgb(if p.light { 0xffffff } else { 0xe8ecf2 })))
            .on_click(cx.listener(move |this, _, window, cx| { action(this, window, cx); cx.notify(); }))
    }
}

pub fn checkbox_box(on: bool, p: Palette) -> Div {
    div().size(px(16.)).rounded(px(4.)).flex().items_center().justify_center().text_size(px(11.)).font_weight(FontWeight::BOLD).text_color(rgb(p.on_accent))
        .when(on, |d| d.bg(rgb(p.accent)).child("✓")).when(!on, |d| d.border_1().border_color(rgb(p.border_hi)).bg(rgb(p.field)))
}

pub fn placeholder_for(key: &'static str) -> &'static str {
    match key {
        "output_dir" => "留空：输出到源文件所在目录",
        "ffmpeg_dir" => "自动检测（PATH / 程序目录 / 常见安装位置）",
        "cache_dir" => "留空：系统临时目录",
        "preset_name" => "输入预设名称",
        "preset_search" => "搜索预设名称 / 格式 / 编码器",
        "meta_search" => "筛选字段名称",
        "anim_fps" => "auto",
        "anim_duration" => "不限",
        "quality" => "92",
        "gm_peak_nits" => "auto",
        k if k.starts_with("tool_") => "留空：自动检测",
        _ => "",
    }
}

pub fn tool_input_key(tool: &str) -> &'static str {
    match tool {
        "ffmpeg" => "tool_ffmpeg", "ffprobe" => "tool_ffprobe", "cjxl" => "tool_cjxl", "djxl" => "tool_djxl",
        "cjpegli" => "tool_cjpegli", "JxrEncApp" => "tool_JxrEncApp", "JxrDecApp" => "tool_JxrDecApp",
        "avifenc" => "tool_avifenc", "dngtool" => "tool_dngtool", "exiftool" => "tool_exiftool",
        "oxipng" => "tool_oxipng", "jpegtran" => "tool_jpegtran", "avifdec" => "tool_avifdec",
        _ => "tool_ffmpeg",
    }
}
pub fn tool_key_from_input(key: &'static str) -> Option<&'static str> {
    match key {
        "tool_ffmpeg" => Some("ffmpeg"), "tool_ffprobe" => Some("ffprobe"), "tool_cjxl" => Some("cjxl"),
        "tool_djxl" => Some("djxl"), "tool_cjpegli" => Some("cjpegli"), "tool_JxrEncApp" => Some("JxrEncApp"),
        "tool_JxrDecApp" => Some("JxrDecApp"), "tool_avifenc" => Some("avifenc"), "tool_dngtool" => Some("dngtool"),
        "tool_exiftool" => Some("exiftool"), "tool_oxipng" => Some("oxipng"), "tool_jpegtran" => Some("jpegtran"),
        "tool_avifdec" => Some("avifdec"), _ => None,
    }
}

fn set_num<T: PartialEq>(dst: &mut T, val: Option<T>) -> bool {
    if let Some(v) = val { if *dst != v { *dst = v; return true; } }
    false
}
fn set_opt_num<T: PartialEq>(dst: &mut Option<T>, val: Option<Option<T>>) -> bool {
    if let Some(v) = val { if *dst != v { *dst = v; return true; } }
    false
}
fn set_opt_num_f64(dst: &mut Option<f64>, val: Option<Option<f64>>) -> bool {
    if let Some(v) = val { if *dst != v { *dst = v; return true; } }
    false
}

fn collect_dir(dir: &Path, settings: &Settings, mode: &str, root: &Path, out: &mut Vec<(PathBuf, Option<PathBuf>)>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_symlink() { continue; }
        if p.is_dir() {
            collect_dir(&p, settings, mode, root, out);
        } else if p.is_file() && settings.accepts_for_scan(&p, mode) {
            out.push((p, Some(root.to_path_buf())));
        }
    }
}

pub fn load_presets() -> Vec<PresetEntry> {
    let mut out: Vec<PresetEntry> = builtin_presets::builtins().into_iter().map(|BuiltinPreset { name, data }| PresetEntry { name: name.into(), source: "内置", data, path: None }).collect();
    let dir = Settings::presets_dir();
    if let Ok(entries) = fs::read_dir(&dir) {
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))).collect();
        files.sort();
        for path in files {
            let Ok(bytes) = fs::read(&path) else { continue };
            let data: Option<PresetData> = serde_json::from_slice::<PresetData>(&bytes).ok().or_else(|| {
                let v: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
                let inner = v.get("Data")?.clone();
                serde_json::from_value(inner).ok()
            });
            if let Some(data) = data {
                let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "未命名预设".into());
                out.push(PresetEntry { name, source: "用户", data, path: Some(path) });
            }
        }
    }
    out
}

pub fn file_size_text(bytes: u64) -> String {
    if bytes >= 1 << 30 { format!("{:.2} GB", bytes as f64 / 1073741824.0) }
    else if bytes >= 1 << 20 { format!("{:.2} MB", bytes as f64 / 1048576.0) }
    else if bytes >= 1 << 10 { format!("{:.1} KB", bytes as f64 / 1024.0) }
    else { format!("{bytes} B") }
}

pub fn human_time(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 { format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) }
}
