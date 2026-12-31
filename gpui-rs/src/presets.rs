use crate::model::{Options, PresetData};

pub struct BuiltinPreset {
    pub name: &'static str,
    pub data: PresetData,
}

fn mk(fmt: &str, quality: i32, f: impl FnOnce(&mut Options)) -> PresetData {
    let mut o = Options::default();
    o.format = fmt.to_string();
    o.quality = quality;
    f(&mut o);
    o.encoder_backend = o.effective_backend().to_string();
    let mut p = PresetData::from(&o);
    p.png_optimizer = if o.format == "png" { Some(o.png_optimizer.clone()) } else { None };
    p
}

pub fn builtins() -> Vec<BuiltinPreset> {
    let mut v = vec![];
    let mut add = |name: &'static str, data: PresetData| v.push(BuiltinPreset { name, data });

    // ── JPEG LI ──
    add("📸 JPEG LI — 高质量 (d=2.0, 4:4:4)", mk("jpg", 92, |o| {
        o.jpeg_encoder = "Cjpegli".into(); o.chroma = "4:4:4".into(); o.cjpegli_chroma = "444".into();
        o.cjpegli_progressive = -1;
    }));
    add("📸 JPEG LI — 平衡 (d=4.0, 4:2:0)", mk("jpg", 84, |o| {
        o.jpeg_encoder = "Cjpegli".into(); o.chroma = "4:2:0".into(); o.cjpegli_chroma = "420".into();
    }));
    add("📸 JPEG LI — 极限压缩 (d=6.0, 渐进)", mk("jpg", 76, |o| {
        o.jpeg_encoder = "Cjpegli".into(); o.chroma = "4:2:0".into(); o.cjpegli_chroma = "420".into();
        o.cjpegli_progressive = 2; o.metadata_mode = "StripAll".into();
    }));

    // ── JPEG XL ──
    add("✨ JPEG XL — 视觉无损 (d=1.0, e=7)", mk("jxl", 93, |o| {
        o.jxl_effort = 7; o.jxl_modular = false; o.jxl_preserve_ultrahdr = true;
    }));
    add("✨ JPEG XL — 平衡 (d=3.0, e=5)", mk("jxl", 80, |o| {
        o.jxl_effort = 5; o.jxl_modular = false; o.jxl_preserve_ultrahdr = true;
    }));
    add("✨ JPEG XL — 无损 (d=0, Modular)", mk("jxl", 100, |o| {
        o.lossless = true; o.jxl_effort = 9; o.jxl_modular = true; o.jxl_preserve_ultrahdr = true;
    }));
    add("⚡ JPEG → JXL 极速无损重封装 (不解码)", mk("jxl", 100, |o| {
        o.jxl_encoder_cjxl = true; o.jxl_lossless_jpeg = true; o.lossless = true; o.jxl_effort = 7;
    }));

    // ── AVIF · AOM ──
    add("🚀 AVIF AOM — 极致质量 (cpu=2, CRF 15, 4:4:4 10-bit)", mk("avif", 92, |o| {
        o.encoder = "libaom-av1".into(); o.chroma = "4:4:4".into(); o.bit_depth = "10".into();
        o.avif_cpu_used = 2; o.avif_tune = "IQ".into(); o.avif_aq_mode = "variance".into();
        o.avif_still = true; o.avif_row_mt = true;
    }));
    add("🚀 AVIF AOM — 高质量 (cpu=4, CRF 22, 4:4:4 10-bit)", mk("avif", 88, |o| {
        o.encoder = "libaom-av1".into(); o.chroma = "4:4:4".into(); o.bit_depth = "10".into();
        o.avif_cpu_used = 4; o.avif_tune = "IQ".into(); o.avif_aq_mode = "variance".into();
        o.avif_still = true; o.avif_row_mt = true;
    }));
    add("🚀 AVIF AOM — 平衡 (cpu=5, CRF 30, 4:2:0 10-bit)", mk("avif", 80, |o| {
        o.encoder = "libaom-av1".into(); o.chroma = "4:2:0".into(); o.bit_depth = "10".into();
        o.avif_cpu_used = 5; o.avif_aq_mode = "variance".into(); o.avif_still = true; o.avif_row_mt = true;
    }));
    add("🚀 AVIF AOM — 无损 (CRF 0, 4:4:4, cpu=1)", mk("avif", 100, |o| {
        o.encoder = "libaom-av1".into(); o.chroma = "4:4:4".into(); o.lossless = true;
        o.avif_cpu_used = 1; o.avif_still = true; o.avif_row_mt = false;
    }));

    // ── AVIF · SVT ──
    add("🚀 AVIF SVT — 极致质量 (preset 2, CRF 18, 4:2:0 10-bit)", mk("avif", 92, |o| {
        o.encoder = "libsvtav1".into(); o.chroma = "4:2:0".into(); o.bit_depth = "10".into();
        o.avif_svt_preset = 2; o.avif_svt_tune = "VMAF".into(); o.avif_still = true; o.avif_row_mt = true;
    }));
    add("🚀 AVIF SVT — 高质量 (preset 4, CRF 24, 4:2:0 10-bit)", mk("avif", 88, |o| {
        o.encoder = "libsvtav1".into(); o.chroma = "4:2:0".into(); o.bit_depth = "10".into();
        o.avif_svt_preset = 4; o.avif_svt_tune = "VMAF".into(); o.avif_still = true; o.avif_row_mt = true;
    }));
    add("🚀 AVIF SVT — 平衡 (preset 7, CRF 32, 4:2:0 10-bit)", mk("avif", 80, |o| {
        o.encoder = "libsvtav1".into(); o.chroma = "4:2:0".into(); o.bit_depth = "10".into();
        o.avif_svt_preset = 7; o.avif_svt_tune = "VMAF".into(); o.avif_still = true; o.avif_row_mt = true;
    }));
    add("🚀 AVIF SVT — 快速批量 (preset 10, CRF 38, 4:2:0 10-bit)", mk("avif", 73, |o| {
        o.encoder = "libsvtav1".into(); o.chroma = "4:2:0".into(); o.bit_depth = "10".into();
        o.avif_svt_preset = 10; o.avif_svt_tune = "VMAF".into(); o.avif_still = true; o.avif_row_mt = true;
        o.metadata_mode = "StripAll".into();
    }));

    // ── AVIF · NVENC ──
    add("🚀 AVIF NVENC — 高质量 (p7, AQ=8, 4:4:4 10-bit)", mk("avif", 90, |o| {
        o.encoder = "av1_nvenc".into(); o.chroma = "4:4:4".into(); o.bit_depth = "10".into();
        o.avif_hw_level = 7; o.avif_hw_preset = "p7".into(); o.avif_nvenc_aq = 8; o.avif_nvenc_spatial_aq = true; o.avif_still = true;
    }));
    add("🚀 AVIF NVENC — 平衡 (p4, AQ=8, 4:2:0 10-bit)", mk("avif", 82, |o| {
        o.encoder = "av1_nvenc".into(); o.chroma = "4:2:0".into(); o.bit_depth = "10".into();
        o.avif_hw_level = 4; o.avif_hw_preset = "p4".into(); o.avif_nvenc_aq = 8; o.avif_nvenc_spatial_aq = true; o.avif_still = true;
    }));
    add("🚀 AVIF NVENC — 快速 (p1, AQ=4, 4:2:0 10-bit)", mk("avif", 80, |o| {
        o.encoder = "av1_nvenc".into(); o.chroma = "4:2:0".into(); o.bit_depth = "10".into();
        o.avif_hw_level = 1; o.avif_hw_preset = "p1".into(); o.avif_nvenc_aq = 4; o.avif_nvenc_spatial_aq = true;
        o.avif_still = true; o.metadata_mode = "StripAll".into();
    }));

    // ── AVIF · QSV ──
    add("🚀 AVIF QSV — 高质量 (slow, CRF 24, 4:2:0 10-bit)", mk("avif", 88, |o| {
        o.encoder = "av1_qsv".into(); o.chroma = "4:2:0".into(); o.bit_depth = "10".into();
        o.avif_hw_level = 5; o.avif_hw_preset = "slow".into(); o.avif_low_power = false; o.avif_still = true;
    }));
    add("🚀 AVIF QSV — 平衡 (medium, CRF 32, 4:2:0 10-bit)", mk("avif", 80, |o| {
        o.encoder = "av1_qsv".into(); o.chroma = "4:2:0".into(); o.bit_depth = "10".into();
        o.avif_hw_level = 4; o.avif_hw_preset = "medium".into(); o.avif_low_power = false; o.avif_still = true;
    }));
    add("🚀 AVIF QSV — 快速 (veryfast, CRF 40, 4:2:0 10-bit)", mk("avif", 73, |o| {
        o.encoder = "av1_qsv".into(); o.chroma = "4:2:0".into(); o.bit_depth = "10".into();
        o.avif_hw_level = 1; o.avif_hw_preset = "veryfast".into(); o.avif_low_power = false; o.avif_still = true;
        o.metadata_mode = "StripAll".into();
    }));

    // ── WebP ──
    add("🌐 WebP — 高质量有损 (q=92, 4:2:0)", mk("webp", 92, |o| {
        o.chroma = "4:2:0".into(); o.webp_preset = "picture".into();
    }));
    add("🌐 WebP — 平衡有损 (q=80, 4:2:0)", mk("webp", 80, |o| {
        o.chroma = "4:2:0".into(); o.webp_preset = "photo".into(); o.metadata_mode = "StripAll".into();
    }));
    add("🌐 WebP — 无损 (压缩级别 4)", mk("webp", 100, |o| {
        o.lossless = true; o.webp_compression = 4; o.chroma = "auto".into();
    }));

    // ── PNG / TIFF / Ultra HDR / GIF ──
    add("🖼 PNG — 最大压缩 (level 9, mixed)", mk("png", 0, |o| {
        o.lossless = true; o.png_pred = "mixed".into();
    }));
    add("🖼 PNG — 快速存档 (level 3, sub)", mk("png", 67, |o| {
        o.lossless = true; o.png_pred = "sub".into();
    }));
    add("🖨 TIFF — LZW 压缩存档 (16-bit)", mk("tiff", 0, |o| {
        o.lossless = true; o.tiff_compression = "lzw".into(); o.bit_depth = "16".into();
    }));
    add("🌅 Ultra HDR — Gain Map JPEG (1000 nit)", mk("jpg", 85, |o| {
        o.jpeg_encoder = "Cjpegli".into(); o.chroma = "4:2:0".into(); o.gainmap_enable = true;
        o.gainmap_follow_main = false; o.gainmap_quality = 75; o.gainmap_nits = 1000;
    }));
    add("🎬 GIF — 调色板优化 (无限循环)", mk("gif", 85, |o| {
        o.gif_palette = true; o.gif_dither = true; o.anim_loop = 0; o.metadata_mode = "StripAll".into();
    }));
    for p in &mut v {
        p.data.concurrency = concurrency_hint(p.name).map(|n| n as i32);
    }
    v
}

/// Concurrency/max-queue hints stored on built-in presets, mirroring the
/// original PresetData values (used when a preset is applied).
pub fn concurrency_hint(name: &str) -> Option<u32> {
    let n = match name {
        n if n.contains("极致质量") || n.contains("无损") || n.contains("视觉无损") || n.contains("Ultra HDR") || n.contains("TIFF") || n.contains("GIF") => 1,
        n if n.contains("平衡") || n.contains("高质量") || n.contains("高质量有损") && n.starts_with("🌐") => 2,
        n if n.contains("快速批量") && n.contains("SVT") => 6,
        n if n.contains("快速") || n.contains("快速存档") || n.contains("最大压缩") => 4,
        _ => 2,
    };
    Some(n)
}
