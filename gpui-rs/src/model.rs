//! Shared data model. `Options` is the live conversion configuration; `PresetData`
//! mirrors the PascalCase JSON schema written by the original Avalonia application,
//! so existing user presets can be imported without conversion.

use serde::{Deserialize, Serialize};

pub const MODES: &[(&str, &str)] = &[("static", "静态图片"), ("animation", "动图 / 视频"), ("raw", "RAW 照片")];

pub const FORMATS: &[(&str, &str, &str)] = &[
    ("jpg", "JPEG", "有损照片 · 体积小"),
    ("png", "PNG", "无损 · 支持透明"),
    ("webp", "WebP", "现代网页图片"),
    ("avif", "AVIF", "AV1 · 高压缩"),
    ("jxl", "JPEG XL", "高效无损 / 有损"),
    ("tiff", "TIFF", "印刷 / 存档"),
    ("jxr", "JPEG XR", "微软 HD Photo"),
    ("gif", "GIF", "调色板动图"),
    ("bmp", "BMP", "无压缩位图"),
    ("apng", "APNG", "无损动图"),
    ("webm", "WebM", "Telegram 贴纸"),
    ("dng", "DNG", "RAW 输出"),
];

pub fn format_label(fmt: &str) -> &'static str {
    match fmt {
        "jpg" | "jpeg" | "jpegli" => "JPEG",
        "png" => "PNG",
        "webp" => "WebP",
        "avif" => "AVIF",
        "jxl" => "JPEG XL",
        "tiff" | "tif" => "TIFF",
        "jxr" => "JPEG XR",
        "gif" => "GIF",
        "bmp" => "BMP",
        "apng" => "APNG",
        "webm" => "WebM",
        "dng" => "DNG",
        _ => "JPEG",
    }
}

pub fn default_quality(fmt: &str) -> i32 {
    match fmt {
        "png" | "apng" => 100,
        "webp" => 95,
        "avif" => 90,
        "jxl" => 90,
        "tiff" | "dng" => 0,
        "gif" => 90,
        "webm" => 52,
        _ => 92,
    }
}

pub fn default_ffmpeg_encoder(fmt: &str) -> &'static str {
    match fmt {
        "jpg" | "jpeg" => "mjpeg",
        "png" => "png",
        "webp" => "libwebp",
        "avif" => "libaom-av1",
        "jxl" => "libjxl",
        "tiff" | "tif" => "tiff",
        "jxr" => "libjxr",
        "gif" => "gif",
        "bmp" => "bmp",
        "apng" => "apng",
        "webm" => "libvpx-vp9",
        "dng" => "dng",
        _ => "mjpeg",
    }
}

pub fn is_lossless_format(fmt: &str) -> bool {
    matches!(fmt, "png" | "tiff" | "tif" | "apng")
}

pub fn map_jxl_distance(q: i32) -> f64 {
    if q >= 100 { 0.0 } else { ((0.1 + (100 - q) as f64 * 0.09) * 10.0).round() / 10.0 }
}

pub fn map_jpegli_distance(q: i32) -> f64 {
    ((100 - q.clamp(0, 100)) as f64 * 25.0 / 100.0 * 10.0).round() / 10.0
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Options {
    pub mode: String,
    pub format: String,
    pub quality: i32,
    pub chroma: String,
    pub bit_depth: String,
    pub color_space: String,
    pub use_advanced_color: bool,
    pub color_primaries: String,
    pub color_trc: String,
    pub color_matrix: String,
    pub color_out_matrix: String,
    pub color_range: String,
    pub tonemap_curve: String,
    pub auto_threads: bool,
    pub single_thread: bool,
    pub threads: u32,
    pub metadata_mode: String,
    pub lossless: bool,
    pub encoder_backend: String,
    pub encoder: String,
    pub jpeg_encoder: String,
    pub jxl_encoder_cjxl: bool,
    pub jpeg_entropy_icc: bool,
    pub jpeg_entropy_level: String,
    pub jpeg_entropy_gainmap: bool,
    pub jpeg_entropy_gainmap_metadata: String,
    pub jpeg_replace_source: bool,
    // PNG
    pub png_pred: String,
    pub png_optimizer: String,
    pub png_dpi: u32,
    // JPEG
    pub jpeg_huffman: String,
    pub jpeg_dct: String,
    pub jpeg_progressive: i32,
    // JPEG LI
    pub cjpegli_chroma: String,
    pub cjpegli_progressive: i32,
    pub cjpegli_optimize: bool,
    pub cjpegli_adaptive_quant: bool,
    pub cjpegli_backend: String,
    pub cjpegli_psnr: f32,
    // WebP
    pub webp_preset: String,
    pub webp_compression: u32,
    // AVIF
    pub avif_cpu_used: u32,
    pub avif_tune: String,
    pub avif_svt_preset: u32,
    pub avif_svt_tune: String,
    pub avif_aq_mode: String,
    pub avif_cdef: bool,
    pub avif_intrabc: bool,
    pub avif_denoise: u32,
    pub avif_still: bool,
    pub avif_row_mt: bool,
    pub avif_hw_preset: String,
    pub avif_hw_level: u32,
    pub avif_nvenc_aq: u32,
    pub avif_nvenc_spatial_aq: bool,
    pub avif_low_power: bool,
    // JXL
    pub jxl_effort: u32,
    pub jxl_modular: bool,
    pub cjxl_effort: u32,
    pub cjxl_progressive: bool,
    pub cjxl_photon_iso: u32,
    pub cjxl_auto_photon: bool,
    pub jxl_lossless_jpeg: bool,
    pub jxl_preserve_ultrahdr: bool,
    // TIFF
    pub tiff_compression: String,
    pub tiff_dpi: u32,
    // GIF / animation
    pub gif_palette: bool,
    pub gif_dither: bool,
    pub anim_fps: Option<u32>,
    pub anim_loop: i32,
    pub anim_scale_w: u32,
    pub anim_duration: Option<f64>,
    // DNG
    pub dng_compression: u32,
    pub dng_jxl_quality: u32,
    pub dng_linear: bool,
    pub dng_jxl_effort: u32,
    pub dng_jxl_decode_speed: u32,
    pub dng_highlight: u32,
    pub dng_bit_depth: u32,
    pub dng_lens: bool,
    // Metadata / privacy
    pub strip_gps: bool,
    pub strip_time: bool,
    pub strip_camera: bool,
    pub strip_all_exif: bool,
    pub strip_xmp: bool,
    pub thumbnail: bool,
    pub thumbnail_size: u32,
    pub thumbnail_quality: u32,
    // Color management
    pub color_strategy: String,
    pub color_engine: String,
    pub color_tone_map: String,
    pub color_gamut_map: bool,
    pub raw_color_target: String,
    pub icc_version: String,
    pub icc_file: String,
    // Gain map (Ultra HDR)
    pub gainmap_enable: bool,
    pub gainmap_type: String,
    pub gainmap_metadata: String,
    pub gainmap_base_gamut: String,
    pub gainmap_follow_main: bool,
    pub gainmap_quality: u32,
    pub gainmap_nits: u32,
    pub gainmap_downsample: u32,
    // Output naming & geometry
    pub append_png_ext: bool,
    pub enable_max_dimension: bool,
    pub max_dimension: u32,
    pub allow_overwrite: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            mode: "static".into(),
            format: "jpg".into(),
            quality: 92,
            chroma: "auto".into(),
            bit_depth: "auto".into(),
            color_space: "auto".into(),
            use_advanced_color: false,
            color_primaries: "auto".into(),
            color_trc: "auto".into(),
            color_matrix: "auto".into(),
            color_out_matrix: "auto".into(),
            color_range: "auto".into(),
            tonemap_curve: "auto".into(),
            auto_threads: true,
            single_thread: false,
            threads: 4,
            metadata_mode: "PreserveAll".into(),
            lossless: false,
            encoder_backend: "Ffmpeg".into(),
            encoder: "mjpeg".into(),
            jpeg_encoder: "Ffmpeg".into(),
            jxl_encoder_cjxl: false,
            jpeg_entropy_icc: true,
            jpeg_entropy_level: "Basic".into(),
            jpeg_entropy_gainmap: false,
            jpeg_entropy_gainmap_metadata: "iso".into(),
            jpeg_replace_source: false,
            png_pred: "mixed".into(),
            png_optimizer: "max".into(),
            png_dpi: 0,
            jpeg_huffman: "optimal".into(),
            jpeg_dct: "auto".into(),
            jpeg_progressive: 0,
            cjpegli_chroma: "auto".into(),
            cjpegli_progressive: -1,
            cjpegli_optimize: true,
            cjpegli_adaptive_quant: true,
            cjpegli_backend: "libjpeg".into(),
            cjpegli_psnr: 0.0,
            webp_preset: "picture".into(),
            webp_compression: 4,
            avif_cpu_used: 5,
            avif_tune: "Default".into(),
            avif_svt_preset: 7,
            avif_svt_tune: "VMAF".into(),
            avif_aq_mode: String::new(),
            avif_cdef: true,
            avif_intrabc: true,
            avif_denoise: 0,
            avif_still: true,
            avif_row_mt: true,
            avif_hw_preset: "p4".into(),
            avif_hw_level: 4,
            avif_nvenc_aq: 8,
            avif_nvenc_spatial_aq: true,
            avif_low_power: false,
            jxl_effort: 7,
            jxl_modular: false,
            cjxl_effort: 7,
            cjxl_progressive: false,
            cjxl_photon_iso: 0,
            cjxl_auto_photon: false,
            jxl_lossless_jpeg: true,
            jxl_preserve_ultrahdr: true,
            tiff_compression: "lzw".into(),
            tiff_dpi: 0,
            gif_palette: true,
            gif_dither: true,
            anim_fps: None,
            anim_loop: -1,
            anim_scale_w: 0,
            anim_duration: None,
            dng_compression: 1,
            dng_jxl_quality: 0,
            dng_linear: false,
            dng_jxl_effort: 7,
            dng_jxl_decode_speed: 1,
            dng_highlight: 1,
            dng_bit_depth: 16,
            dng_lens: false,
            strip_gps: false,
            strip_time: false,
            strip_camera: false,
            strip_all_exif: false,
            strip_xmp: false,
            thumbnail: false,
            thumbnail_size: 160,
            thumbnail_quality: 75,
            color_strategy: "Recommended".into(),
            color_engine: "auto".into(),
            color_tone_map: "auto".into(),
            color_gamut_map: false,
            raw_color_target: "rec2020".into(),
            icc_version: "v4".into(),
            icc_file: String::new(),
            gainmap_enable: false,
            gainmap_type: "gray".into(),
            gainmap_metadata: "iso".into(),
            gainmap_base_gamut: "srgb".into(),
            gainmap_follow_main: true,
            gainmap_quality: 75,
            gainmap_nits: 1000,
            gainmap_downsample: 2,
            append_png_ext: false,
            enable_max_dimension: false,
            max_dimension: 1920,
            allow_overwrite: true,
        }
    }
}

impl Options {
    pub fn is_animation(&self) -> bool { self.mode == "animation" }
    pub fn is_raw(&self) -> bool { self.mode == "raw" }
    pub fn is_lossless(&self) -> bool { self.lossless || is_lossless_format(&self.format) }

    pub fn set_format(&mut self, fmt: &str) {
        self.format = fmt.to_string();
        self.quality = default_quality(fmt);
        self.encoder = default_ffmpeg_encoder(fmt).to_string();
        self.lossless = is_lossless_format(fmt) || matches!(fmt, "png" | "apng") && self.format == "png";
        if is_lossless_format(fmt) { self.lossless = true; }
        match fmt {
            "jpg" => {
                self.jpeg_encoder = "Ffmpeg".into();
                self.encoder_backend = "Ffmpeg".into();
            }
            "jxl" => {
                self.jxl_encoder_cjxl = false;
                self.encoder_backend = "Ffmpeg".into();
            }
            "jxr" => self.encoder_backend = "Jxr".into(),
            "dng" => self.encoder_backend = "Dng".into(),
            _ => self.encoder_backend = "Ffmpeg".into(),
        }
        self.gainmap_enable = false;
    }

    pub fn effective_backend(&self) -> &str {
        match self.format.as_str() {
            "jxr" => "Jxr",
            "dng" => "Dng",
            "jxl" if self.jxl_encoder_cjxl => "Cjxl",
            "jpg" if self.jpeg_encoder == "Cjpegli" => "Cjpegli",
            "jpg" if self.jpeg_encoder == "EntropyOnly" => "EntropyOnly",
            _ => "Ffmpeg",
        }
    }

    pub fn encoder_caption(&self) -> String {
        match self.format.as_str() {
            "jpg" => match self.jpeg_encoder.as_str() {
                "Cjpegli" => "cjpegli · JPEG LI".into(),
                "EntropyOnly" => "jpegtran · 仅熵编码".into(),
                _ => format!("FFmpeg · {}", if self.encoder.is_empty() { "mjpeg" } else { &self.encoder }),
            },
            "jxl" if self.jxl_encoder_cjxl => "cjxl · 外部编码器".into(),
            "jxr" => "JxrEncApp · 外部编码器".into(),
            "dng" => "dngtool · RAW 编码".into(),
            f => format!("FFmpeg · {}", if self.encoder.is_empty() { default_ffmpeg_encoder(f) } else { &self.encoder }),
        }
    }

    pub fn quality_label(&self) -> String {
        self.quality_label_with(&self.format, self.quality)
    }

    pub fn quality_label_with(&self, fmt: &str, q: i32) -> String {
        let q = q.clamp(0, 100);
        match fmt {
            "jpg" if self.jpeg_encoder == "Cjpegli" => format!("质量 {q}% → distance {:.1}", map_jpegli_distance(q)),
            "jpg" if self.jpeg_encoder == "EntropyOnly" => "保持 DCT / 量化表，仅优化熵编码".into(),
            "jpg" => format!("质量 {q}% → q:v {}", (2.0 + (100 - q) as f64 * 29.0 / 100.0).round() as i32),
            "png" => format!("压缩 {q}% → level {}", ((100 - q) as f64 * 9.0 / 100.0).round() as i32),
            "apng" => "无损动图 · 质量锁定".into(),
            "webp" => if self.lossless { format!("无损 · 压缩级别 {}", self.webp_compression.min(6)) } else { format!("质量 {q}% → q:v {q}") },
            "avif" => format!("质量 {q}% → CRF {}", ((100 - q) as f64 * 63.0 / 100.0).round() as i32),
            "webm" => format!("质量 {q}% → CRF {}", ((100 - q) as f64 * 63.0 / 100.0).round() as i32),
            "jxl" => if self.lossless { "无损 · distance 0".into() } else { format!("质量 {q}% → distance {:.1}", map_jxl_distance(q)) },
            "tiff" => "无损格式 · 压缩算法单独设置".into(),
            "gif" => format!("质量 {q}% · 调色板量化"),
            "bmp" => "位图 · 无压缩（质量不适用）".into(),
            "dng" => "RAW 压缩参数见 RAW / DNG 页".into(),
            "jxr" => format!("质量 {q}% · JxrEncApp 缩放因子"),
            _ => format!("质量 {q}%"),
        }
    }

    pub fn quality_unit(&self) -> &'static str {
        match self.format.as_str() {
            "jpg" if self.jpeg_encoder == "Cjpegli" => "distance",
            "jpg" => "q:v",
            "png" => "level",
            "webp" => "q:v",
            "avif" | "webm" => "CRF",
            "jxl" => "distance",
            "tiff" => "无损",
            _ => "质量",
        }
    }

    pub fn sync_backend(&mut self) {
        self.encoder_backend = match self.format.as_str() {
            "jxr" => "Jxr".into(),
            "dng" => "Dng".into(),
            "jxl" if self.jxl_encoder_cjxl => "Cjxl".into(),
            "jpg" if self.jpeg_encoder == "Cjpegli" => "Cjpegli".into(),
            _ => "Ffmpeg".into(),
        };
    }
}


/// Import/export schema: PascalCase property names, every key optional so old
/// presets and partial hand-written presets load cleanly.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct PresetData {
        pub format: Option<String>,
    pub quality: Option<i32>,
    pub chroma: Option<String>,
    pub bit_depth: Option<String>,
    pub color_space: Option<String>,
    pub use_advanced_color: Option<bool>,
    pub color_primaries: Option<String>,
    pub color_trc: Option<String>,
    pub color_matrix: Option<String>,
    pub color_out_matrix: Option<String>,
    pub color_range: Option<String>,
    pub tonemap_curve: Option<String>,
    pub auto_threads: Option<bool>,
    pub single_thread: Option<bool>,
    pub manual_threads: Option<u32>,
    pub metadata_mode: Option<String>,
    pub lossless: Option<bool>,
    pub use_advanced_codec: Option<bool>,
    pub encoder_backend: Option<String>,
    pub encoder_name: Option<String>,
    pub jpeg_encoder: Option<String>,
    pub jpeg_entropy_icc_optimize: Option<bool>,
    pub jpeg_entropy_level: Option<String>,
    pub jpeg_entropy_gainmap: Option<bool>,
    pub jpeg_entropy_gainmap_metadata: Option<String>,
    pub png_pred: Option<String>,
    pub png_optimizer: Option<String>,
    pub png_dpi: Option<u32>,
    pub webp_preset: Option<String>,
    pub webp_compression_level: Option<u32>,
    pub avif_cpu_used: Option<u32>,
    pub avif_tune: Option<String>,
    pub avif_preset: Option<String>,
    pub avif_still_picture: Option<bool>,
    pub jxl_effort: Option<u32>,
    pub jxl_modular: Option<bool>,
    pub jpeg_huffman: Option<String>,
    pub jpeg_dct: Option<String>,
    pub jpeg_progressive_id: Option<i32>,
    pub jxl_preserve_ultrahdr: Option<bool>,
    pub jxl_lossless_jpeg: Option<bool>,
    pub tiff_compression_algo: Option<String>,
    pub tiff_dpi: Option<u32>,
    pub jpeg_gain_map: Option<bool>,
    pub jpeg_gain_map_quality: Option<i32>,
    pub jpeg_gain_map_target_nits: Option<u32>,
    pub jpeg_gain_map_multichannel: Option<bool>,
    pub jpeg_gain_map_downsample: Option<u32>,
    pub jpeg_gain_map_base_gamut: Option<String>,
    pub jpeg_gain_map_metadata: Option<String>,
    pub dng_compression: Option<u32>,
    pub dng_jxl_quality: Option<u32>,
    pub dng_linear: Option<bool>,
    pub dng_jxl_effort: Option<u32>,
    pub dng_jxl_decode_speed: Option<u32>,
    pub dng_highlight_mode: Option<u32>,
    pub dng_bit_depth: Option<u32>,
    pub dng_lens_correction: Option<bool>,
    pub append_png_extension: Option<bool>,
    pub avif_svt_preset: Option<u32>,
    pub avif_svt_tune: Option<String>,
    pub avif_hw_preset: Option<String>,
    pub avif_hw_preset_level: Option<u32>,
    pub avif_row_mt: Option<bool>,
    pub avif_aq_mode: Option<String>,
    pub avif_enable_cdef: Option<bool>,
    pub avif_enable_intrabc: Option<bool>,
    pub avif_denoise_level: Option<u32>,
    pub avif_nvenc_aq_strength: Option<u32>,
    pub avif_nvenc_spatial_aq: Option<bool>,
    pub avif_low_power: Option<bool>,
    pub cjpegli_chroma_subsampling: Option<String>,
    pub cjpegli_progressive_id: Option<i32>,
    pub cjpegli_optimize: Option<bool>,
    pub cjpegli_adaptive_quant: Option<bool>,
    pub cjpegli_encoder_backend: Option<String>,
    pub cjpegli_psnr_target: Option<f32>,
    pub cjxl_progressive: Option<bool>,
    pub cjxl_photon_noise_iso: Option<u32>,
    pub cjxl_auto_photon_noise: Option<bool>,
    pub strip_exif_gps: Option<bool>,
    pub strip_exif_time: Option<bool>,
    pub strip_exif_camera: Option<bool>,
    pub strip_exif_all: Option<bool>,
    pub strip_xmp: Option<bool>,
    pub enable_thumbnail: Option<bool>,
    pub thumbnail_long_edge: Option<u32>,
    pub thumbnail_quality: Option<u32>,
    pub concurrency: Option<i32>,
    pub max_queue_size: Option<i32>,
    pub animation_fps: Option<u32>,
    pub animation_loop: Option<i32>,
    pub gif_palette_optimize: Option<bool>,
    pub gif_dither: Option<bool>,
    pub animation_scale_w: Option<u32>,
    pub animation_duration: Option<f64>,
    pub icc_mode: Option<String>,
    pub color_strategy: Option<String>,
    pub icc_file_path: Option<String>,
    pub icc_profile_version: Option<String>,
    pub enable_max_dimension: Option<bool>,
    pub max_dimension: Option<u32>,
    pub conversion_mode: Option<i32>,
    pub color_gamut_map: Option<String>,
    pub raw_color_target: Option<String>,
    pub color_tone_map: Option<String>,
    pub color_engine: Option<String>,
    pub cjxl_effort: Option<u32>,
    pub anim_fps: Option<u32>,
    pub anim_loop: Option<i32>,
    pub anim_scale_w: Option<u32>,
    pub anim_duration: Option<f64>,
}

impl From<&Options> for PresetData {
    fn from(o: &Options) -> Self {
        let adv = o.use_advanced_color;
        let color_opt = |v: &str| if adv && !v.is_empty() && v != "auto" { Some(v.to_string()) } else { None };
        let out_matrix = if !o.color_out_matrix.is_empty() && o.color_out_matrix != "auto" { Some(o.color_out_matrix.clone()) } else { None };
        Self {
            format: Some(o.format.clone()),
            quality: Some(o.quality),
            chroma: Some(o.chroma.clone()),
            bit_depth: Some(o.bit_depth.clone()),
            color_space: color_opt(&o.color_space),
            use_advanced_color: Some(o.use_advanced_color),
            color_primaries: color_opt(&o.color_primaries),
            color_trc: color_opt(&o.color_trc),
            color_matrix: color_opt(&o.color_matrix),
            color_out_matrix: out_matrix,
            color_range: color_opt(&o.color_range),
            tonemap_curve: None,
            auto_threads: Some(o.auto_threads),
            single_thread: Some(o.single_thread),
            manual_threads: Some(o.threads),
            metadata_mode: Some(o.metadata_mode.clone()),
            lossless: Some(o.lossless),
            use_advanced_codec: Some(true),
            encoder_backend: Some(o.effective_backend().into()),
            encoder_name: Some(o.encoder.clone()),
            jpeg_encoder: Some(o.jpeg_encoder.clone()),
            jpeg_entropy_icc_optimize: Some(o.jpeg_entropy_icc),
            jpeg_entropy_level: Some(o.jpeg_entropy_level.clone()),
            jpeg_entropy_gainmap: Some(o.jpeg_entropy_gainmap),
            jpeg_entropy_gainmap_metadata: Some(o.jpeg_entropy_gainmap_metadata.clone()),
            png_pred: Some(o.png_pred.clone()),
            png_optimizer: Some(o.png_optimizer.clone()),
            png_dpi: Some(o.png_dpi),
            webp_preset: Some(o.webp_preset.clone()),
            webp_compression_level: Some(o.webp_compression),
            avif_cpu_used: Some(o.avif_cpu_used),
            avif_tune: Some(o.avif_tune.clone()),
            avif_still_picture: Some(o.avif_still),
            jxl_effort: Some(o.jxl_effort),
            jxl_modular: Some(o.jxl_modular),
            jpeg_huffman: Some(o.jpeg_huffman.clone()),
            jpeg_dct: Some(o.jpeg_dct.clone()),
            jpeg_progressive_id: Some(o.jpeg_progressive),
            jxl_preserve_ultrahdr: Some(o.jxl_preserve_ultrahdr),
            jxl_lossless_jpeg: Some(o.jxl_lossless_jpeg),
            tiff_compression_algo: Some(o.tiff_compression.clone()),
            tiff_dpi: Some(o.tiff_dpi),
            jpeg_gain_map: Some(o.gainmap_enable),
            jpeg_gain_map_quality: Some(if o.gainmap_follow_main { -1 } else { o.gainmap_quality as i32 }),
            jpeg_gain_map_target_nits: Some(o.gainmap_nits),
            jpeg_gain_map_multichannel: Some(o.gainmap_type == "rgb"),
            jpeg_gain_map_downsample: Some(o.gainmap_downsample),
            jpeg_gain_map_base_gamut: Some(o.gainmap_base_gamut.clone()),
            jpeg_gain_map_metadata: Some(o.gainmap_metadata.clone()),
            dng_compression: Some(o.dng_compression),
            dng_jxl_quality: Some(o.dng_jxl_quality),
            dng_linear: Some(o.dng_linear),
            dng_jxl_effort: Some(o.dng_jxl_effort),
            dng_jxl_decode_speed: Some(o.dng_jxl_decode_speed),
            dng_highlight_mode: Some(o.dng_highlight),
            dng_bit_depth: Some(o.dng_bit_depth),
            dng_lens_correction: Some(o.dng_lens),
            append_png_extension: Some(o.append_png_ext),
            avif_svt_preset: Some(o.avif_svt_preset),
            avif_svt_tune: Some(o.avif_svt_tune.clone()),
            avif_hw_preset: Some(o.avif_hw_preset.clone()),
            avif_hw_preset_level: Some(o.avif_hw_level),
            avif_row_mt: Some(o.avif_row_mt),
            avif_aq_mode: Some(o.avif_aq_mode.clone()),
            avif_enable_cdef: Some(o.avif_cdef),
            avif_enable_intrabc: Some(o.avif_intrabc),
            avif_denoise_level: Some(o.avif_denoise),
            avif_nvenc_aq_strength: Some(o.avif_nvenc_aq),
            avif_nvenc_spatial_aq: Some(o.avif_nvenc_spatial_aq),
            avif_low_power: Some(o.avif_low_power),
            cjpegli_chroma_subsampling: Some(o.cjpegli_chroma.clone()),
            cjpegli_progressive_id: Some(o.cjpegli_progressive),
            cjpegli_optimize: Some(o.cjpegli_optimize),
            cjpegli_adaptive_quant: Some(o.cjpegli_adaptive_quant),
            cjpegli_encoder_backend: Some(o.cjpegli_backend.clone()),
            cjpegli_psnr_target: Some(o.cjpegli_psnr),
            cjxl_progressive: Some(o.cjxl_progressive),
            cjxl_photon_noise_iso: Some(o.cjxl_photon_iso),
            cjxl_auto_photon_noise: Some(o.cjxl_auto_photon),
            strip_exif_gps: Some(o.strip_gps),
            strip_exif_time: Some(o.strip_time),
            strip_exif_camera: Some(o.strip_camera),
            strip_exif_all: Some(o.strip_all_exif),
            strip_xmp: Some(o.strip_xmp),
            enable_thumbnail: Some(o.thumbnail),
            thumbnail_long_edge: Some(o.thumbnail_size),
            thumbnail_quality: Some(o.thumbnail_quality),
            animation_fps: o.anim_fps,
            animation_loop: Some(o.anim_loop),
            gif_palette_optimize: Some(o.gif_palette),
            gif_dither: Some(o.gif_dither),
            animation_scale_w: Some(o.anim_scale_w),
            animation_duration: Some(o.anim_duration.unwrap_or(0.0)),
            color_strategy: Some(o.color_strategy.clone()),
            icc_file_path: Some(o.icc_file.clone()),
            icc_profile_version: Some(o.icc_version.clone()),
            enable_max_dimension: Some(o.enable_max_dimension),
            max_dimension: Some(o.max_dimension),
            conversion_mode: Some(match o.mode.as_str() { "animation" => 1, "raw" => 2, _ => 0 }),
            color_gamut_map: Some(if o.color_gamut_map { "on".into() } else { "off".into() }),
            raw_color_target: Some(o.raw_color_target.clone()),
            color_tone_map: Some(o.color_tone_map.clone()),
            color_engine: Some(o.color_engine.clone()),
            cjxl_effort: Some(o.cjxl_effort),
            anim_fps: o.anim_fps,
            anim_loop: Some(o.anim_loop),
            anim_scale_w: Some(o.anim_scale_w),
            anim_duration: o.anim_duration,
            ..Default::default()
        }
    }
}

impl PresetData {
    /// Apply only the keys present in this preset; null/absent keys preserve the
    /// current option value, matching the original application's semantics.
    pub fn apply_to(&self, o: &mut Options) {
        if let Some(v) = &self.format { let f = v.to_lowercase(); let f = match f.as_str() { "jpeg" => "jpg", "jpeg xl" => "jxl", "jpeg xr" => "jxr", "tif" => "tiff", x => x }.to_string(); o.format = f; }
        if let Some(v) = self.quality { o.quality = v; }
        if let Some(v) = &self.chroma { o.chroma = v.clone(); }
        if let Some(v) = &self.bit_depth { o.bit_depth = v.clone(); }
        if let Some(v) = &self.color_space { o.color_space = v.clone(); }
        if let Some(v) = self.use_advanced_color { o.use_advanced_color = v; }
        if let Some(v) = &self.color_primaries { o.color_primaries = v.clone(); }
        if let Some(v) = &self.color_trc { o.color_trc = v.clone(); }
        if let Some(v) = &self.color_matrix { o.color_matrix = v.clone(); }
        if let Some(v) = &self.color_out_matrix { o.color_out_matrix = v.clone(); }
        if let Some(v) = &self.color_range { o.color_range = v.clone(); }
        if let Some(v) = &self.tonemap_curve { o.tonemap_curve = v.clone(); }
        if let Some(v) = self.auto_threads { o.auto_threads = v; }
        if let Some(v) = self.single_thread { o.single_thread = v; }
        if let Some(v) = self.manual_threads { o.threads = v; }
        if let Some(v) = &self.metadata_mode { o.metadata_mode = v.clone(); }
        if let Some(v) = self.lossless { o.lossless = v; }
        if let Some(v) = &self.encoder_backend { o.encoder_backend = v.clone(); }
        if let Some(v) = &self.encoder_name { o.encoder = v.clone(); }
        if let Some(v) = &self.jpeg_encoder {
            o.jpeg_encoder = v.clone();
        } else if let Some(b) = &self.encoder_backend {
            if b.eq_ignore_ascii_case("Cjpegli") { o.jpeg_encoder = "Cjpegli".into(); }
        }
        if let Some(v) = self.jpeg_entropy_icc_optimize { o.jpeg_entropy_icc = v; }
        if let Some(v) = &self.jpeg_entropy_level { o.jpeg_entropy_level = v.clone(); }
        if let Some(v) = self.jpeg_entropy_gainmap { o.jpeg_entropy_gainmap = v; }
        if let Some(v) = &self.jpeg_entropy_gainmap_metadata { o.jpeg_entropy_gainmap_metadata = v.clone(); }
        if let Some(v) = &self.png_pred { o.png_pred = v.clone(); }
        o.png_optimizer = self.png_optimizer.clone().unwrap_or_else(|| "off".into());
        if let Some(v) = self.png_dpi { o.png_dpi = v; }
        if let Some(v) = &self.webp_preset { o.webp_preset = v.clone(); }
        if let Some(v) = self.webp_compression_level { o.webp_compression = v; }
        if let Some(v) = self.avif_cpu_used { o.avif_cpu_used = v; }
        if let Some(v) = &self.avif_tune { o.avif_tune = v.clone(); }
        if let Some(v) = self.avif_still_picture { o.avif_still = v; }
        if let Some(v) = self.jxl_effort { o.jxl_effort = v; }
        if let Some(v) = self.jxl_modular { o.jxl_modular = v; }
        if let Some(v) = &self.jpeg_huffman { o.jpeg_huffman = v.clone(); }
        if let Some(v) = &self.jpeg_dct { o.jpeg_dct = v.clone(); }
        if let Some(v) = self.jpeg_progressive_id { o.jpeg_progressive = v; }
        if let Some(v) = self.jxl_preserve_ultrahdr { o.jxl_preserve_ultrahdr = v; }
        if let Some(v) = self.jxl_lossless_jpeg { o.jxl_lossless_jpeg = v; }
        if let Some(v) = &self.tiff_compression_algo { o.tiff_compression = v.clone(); }
        if let Some(v) = self.tiff_dpi { o.tiff_dpi = v; }
        if let Some(v) = self.jpeg_gain_map { o.gainmap_enable = v; }
        if let Some(v) = self.jpeg_gain_map_quality { o.gainmap_follow_main = v < 0; if v >= 0 { o.gainmap_quality = v as u32; } }
        if let Some(v) = self.jpeg_gain_map_target_nits { o.gainmap_nits = v; }
        if let Some(v) = self.jpeg_gain_map_multichannel { o.gainmap_type = if v { "rgb".into() } else { "gray".into() }; }
        if let Some(v) = self.jpeg_gain_map_downsample { o.gainmap_downsample = v; }
        if let Some(v) = &self.jpeg_gain_map_base_gamut { o.gainmap_base_gamut = v.clone(); }
        if let Some(v) = &self.jpeg_gain_map_metadata { o.gainmap_metadata = v.clone(); }
        if let Some(v) = self.dng_compression { o.dng_compression = v; }
        if let Some(v) = self.dng_jxl_quality { o.dng_jxl_quality = v; }
        if let Some(v) = self.dng_linear { o.dng_linear = v; }
        if let Some(v) = self.dng_jxl_effort { o.dng_jxl_effort = v; }
        if let Some(v) = self.dng_jxl_decode_speed { o.dng_jxl_decode_speed = v; }
        if let Some(v) = self.dng_highlight_mode { o.dng_highlight = v; }
        if let Some(v) = self.dng_bit_depth { o.dng_bit_depth = v; }
        if let Some(v) = self.dng_lens_correction { o.dng_lens = v; }
        if let Some(v) = self.append_png_extension { o.append_png_ext = v; }
        if let Some(v) = self.avif_svt_preset { o.avif_svt_preset = v; }
        if let Some(v) = &self.avif_svt_tune { o.avif_svt_tune = v.clone(); }
        if let Some(v) = &self.avif_hw_preset { o.avif_hw_preset = v.clone(); }
        if let Some(v) = self.avif_hw_preset_level { o.avif_hw_level = v; }
        if let Some(v) = self.avif_row_mt { o.avif_row_mt = v; }
        if let Some(v) = &self.avif_aq_mode { o.avif_aq_mode = v.clone(); }
        if let Some(v) = self.avif_enable_cdef { o.avif_cdef = v; }
        if let Some(v) = self.avif_enable_intrabc { o.avif_intrabc = v; }
        if let Some(v) = self.avif_denoise_level { o.avif_denoise = v; }
        if let Some(v) = self.avif_nvenc_aq_strength { o.avif_nvenc_aq = v; }
        if let Some(v) = self.avif_nvenc_spatial_aq { o.avif_nvenc_spatial_aq = v; }
        if let Some(v) = self.avif_low_power { o.avif_low_power = v; }
        if let Some(v) = &self.cjpegli_chroma_subsampling { o.cjpegli_chroma = v.clone(); }
        if let Some(v) = self.cjpegli_progressive_id { o.cjpegli_progressive = v; }
        if let Some(v) = self.cjpegli_optimize { o.cjpegli_optimize = v; }
        if let Some(v) = self.cjpegli_adaptive_quant { o.cjpegli_adaptive_quant = v; }
        if let Some(v) = &self.cjpegli_encoder_backend { o.cjpegli_backend = v.clone(); }
        if let Some(v) = self.cjpegli_psnr_target { o.cjpegli_psnr = v; }
        if let Some(v) = self.cjxl_progressive { o.cjxl_progressive = v; }
        if let Some(v) = self.cjxl_photon_noise_iso { o.cjxl_photon_iso = v; }
        if let Some(v) = self.cjxl_auto_photon_noise { o.cjxl_auto_photon = v; }
        if let Some(v) = self.strip_exif_gps { o.strip_gps = v; }
        if let Some(v) = self.strip_exif_time { o.strip_time = v; }
        if let Some(v) = self.strip_exif_camera { o.strip_camera = v; }
        if let Some(v) = self.strip_exif_all { o.strip_all_exif = v; }
        if let Some(v) = self.strip_xmp { o.strip_xmp = v; }
        if let Some(v) = self.enable_thumbnail { o.thumbnail = v; }
        if let Some(v) = self.thumbnail_long_edge { o.thumbnail_size = v; }
        if let Some(v) = self.thumbnail_quality { o.thumbnail_quality = v; }
        if let Some(v) = self.animation_fps.or(self.anim_fps) { o.anim_fps = Some(v); }
        if let Some(v) = self.animation_loop.or(self.anim_loop) { o.anim_loop = v; }
        if let Some(v) = self.gif_palette_optimize { o.gif_palette = v; }
        if let Some(v) = self.gif_dither { o.gif_dither = v; }
        if let Some(v) = self.animation_scale_w.or(self.anim_scale_w) { o.anim_scale_w = v; }
        if let Some(v) = self.animation_duration.or(self.anim_duration) { o.anim_duration = if v > 0.0 { Some(v) } else { None }; }
        if let Some(v) = &self.color_strategy { o.color_strategy = v.clone(); }
        else if let Some(v) = &self.icc_mode { o.color_strategy = match v.as_str() { "CarryIcc" => "Carry", "BakeToStandard" => "CicpOnly", "BakeOnly" => "Manual", _ => "Recommended" }.into(); }
        if let Some(v) = &self.icc_file_path { o.icc_file = v.clone(); }
        if let Some(v) = &self.icc_profile_version { o.icc_version = v.clone(); }
        if let Some(v) = self.enable_max_dimension { o.enable_max_dimension = v; }
        if let Some(v) = self.max_dimension { o.max_dimension = v; }
        if let Some(v) = self.conversion_mode { o.mode = match v { 1 => "animation", 2 => "raw", _ => "static" }.into(); }
        if let Some(v) = &self.color_gamut_map { o.color_gamut_map = v == "on"; }
        if let Some(v) = &self.raw_color_target { o.raw_color_target = v.clone(); }
        if let Some(v) = &self.color_tone_map { o.color_tone_map = v.clone(); }
        if let Some(v) = &self.color_engine { o.color_engine = v.clone(); }
        if let Some(v) = self.cjxl_effort { o.cjxl_effort = v; }
        if v_eq(&self.format, "jxl") { o.jxl_encoder_cjxl = self.encoder_backend.as_deref().is_some_and(|b| b.eq_ignore_ascii_case("Cjxl")); }
        o.sync_backend();
        o.encoder_backend = o.effective_backend().to_string();
    }
}

fn v_eq(v: &Option<String>, s: &str) -> bool {
    v.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(s))
}

pub fn preset_summary(p: &PresetData) -> String {
    let fmt = p.format.as_deref().unwrap_or("?").to_uppercase();
    let q = p.quality.map(|q| format!(" · Q{q}")).unwrap_or_default();
    let enc = p.encoder_backend.as_deref().unwrap_or("Ffmpeg");
    let ls = if p.lossless == Some(true) { " · 无损" } else { "" };
    format!("{fmt}{q} · {enc}{ls}")
}

pub fn format_quality_value(o: &Options) -> String {
    o.quality_label()
}
