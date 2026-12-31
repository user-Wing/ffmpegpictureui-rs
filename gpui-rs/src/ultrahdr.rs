//! JPEG Ultra HDR (ISO 21496-1 gain map + MPF) composition.
//!
//! Container layout follows libultrahdr's APP1 XMP / APP2 ISO / APP2 MPF
//! structure (CIPA DC-007 multi-picture JPEG). The base image is encoded by
//! FFmpeg/JPEG and the gain map by the `image` crate; all container bytes are
//! assembled here without any external Ultra HDR library.

use crate::engine;
use crate::settings::Settings;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{ExtendedColorType, ImageReader};
use std::fs;
use std::path::Path;

pub const SDR_WHITE_NITS: f64 = 203.0;
const OFFSET: f64 = 1.0 / 64.0;

#[derive(Clone, Debug)]
pub struct ComposeParams {
    pub base_quality: u8,
    pub gain_quality: u8,
    pub peak_nits: Option<u32>,
    pub multichannel: bool,
    pub downsample: u32,
    pub metadata: String, // iso | xmp | both
    pub base_gamut: String,
    /// Optional override when the container carries no transfer tag.
    pub hdr_transfer: Option<String>,
}

struct Decoded {
    width: u32,
    height: u32,
    rgb16: image::ImageBuffer<image::Rgb<u16>, Vec<u16>>,
}

fn decode_rgb16(settings: &Settings, input: &Path, tmp: &Path, tag: &str) -> Result<Decoded, String> {
    let png = tmp.join(format!("{tag}-decoded.png"));
    let mut cmd = std::process::Command::new(settings.ffmpeg());
    cmd.args(["-y", "-hide_banner", "-v", "error", "-i"]).arg(input)
        .args(["-frames:v", "1", "-pix_fmt", "rgb48be"]).arg(&png);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| format!("无法调用 FFmpeg 解码 {}：{e}", input.display()))?;
    if !out.status.success() {
        return Err(format!("FFmpeg 解码失败（{}）：{}", input.display(), String::from_utf8_lossy(&out.stderr).trim()));
    }
    let img = ImageReader::open(&png).map_err(|e| e.to_string())?.decode().map_err(|e| e.to_string())?;
    let rgb16 = img.to_rgb16();
    let (width, height) = rgb16.dimensions();
    if width == 0 || height == 0 { return Err("输入图像尺寸为空".into()); }
    Ok(Decoded { width, height, rgb16 })
}

fn srgb_eotf(v: f64) -> f64 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn pq_eotf(v: f64) -> f64 {
    let v = v.clamp(0.0, 1.0);
    const M1: f64 = 2610.0 / 16384.0;
    const M2: f64 = 2523.0 / 4096.0 * 128.0;
    const C1: f64 = 3424.0 / 4096.0;
    const C2: f64 = 2413.0 / 4096.0 * 32.0;
    const C3: f64 = 2392.0 / 4096.0 * 32.0;
    let p = v.powf(1.0 / M2);
    let l = ((p - C1).max(0.0) / (C2 - C3 * p).max(1e-12)).powf(1.0 / M1);
    l * 10000.0 / SDR_WHITE_NITS
}

fn hlg_eotf_norm(v: f64) -> f64 {
    // ITU-R BT.2100 HLG inverse OETF for scene light, followed by a 1000-nit
    // display OOTF (system gamma 1.2). Returned relative to SDR white (203 nit).
    let v = v.clamp(0.0, 1.0);
    const A: f64 = 0.17883277;
    const B: f64 = 0.28466892;
    const C: f64 = 0.55991073;
    let scene = if v <= 0.5 { v * v / 3.0 } else { ((v - C).exp() + B) / 12.0 };
    scene.powf(1.2) * 1000.0 / SDR_WHITE_NITS
}

fn linear_from_encoded(v: f64, transfer: &str, is_base: bool) -> f64 {
    if is_base { return srgb_eotf(v); }
    match transfer {
        "smpte2084" => pq_eotf(v),
        "arib-std-b67" => hlg_eotf_norm(v),
        _ => srgb_eotf(v),
    }
}

fn fraction(v: f64) -> (i64, u32) {
    if !v.is_finite() { return (0, 1); }
    if v == 0.0 { return (0, 1); }
    let sign = if v < 0.0 { -1i64 } else { 1i64 };
    let x = v.abs();
    if x > 2000.0 { return (sign * (x * 1024.0).round() as i64, 1024); }
    let den = 1_000_000i64;
    let num = (x * den as f64).round() as i64;
    let (mut a, mut b) = (num.abs(), den);
    while b != 0 { let t = a % b; a = b; b = t; }
    let g = a.max(1);
    (sign * num / g, (den / g) as u32)
}

fn push_u32(v: &mut Vec<u8>, x: u32) { v.extend_from_slice(&x.to_be_bytes()); }
fn push_i32(v: &mut Vec<u8>, x: i32) { v.extend_from_slice(&x.to_be_bytes()); }

struct Meta {
    log_min: f64,
    log_max: f64,
    gamma: f64,
    offset_sdr: f64,
    offset_hdr: f64,
    log_cap_min: f64,
    log_cap_max: f64,
    multichannel: bool,
}

fn iso_payload(m: &Meta) -> Vec<u8> {
    let mut v = vec![];
    v.extend_from_slice(&0u16.to_be_bytes()); // minimum_version
    v.extend_from_slice(&0u16.to_be_bytes()); // writer_version
    let channels = if m.multichannel { 3usize } else { 1usize };
    let flags: u8 = 0x40 | if m.multichannel { 0x80 } else { 0 }; // use base colour space + optional multichannel
    v.push(flags);
    let (n, d) = fraction(m.log_cap_min); push_u32(&mut v, n.max(0) as u32); push_u32(&mut v, d);
    let (n, d) = fraction(m.log_cap_max); push_u32(&mut v, n.max(0) as u32); push_u32(&mut v, d);
    for _ in 0..channels {
        let (n, d) = fraction(m.log_min); push_i32(&mut v, n as i32); push_u32(&mut v, d);
        let (n, d) = fraction(m.log_max); push_i32(&mut v, n as i32); push_u32(&mut v, d);
        let (n, d) = fraction(m.gamma); push_u32(&mut v, n.max(0) as u32); push_u32(&mut v, d);
        let (n, d) = fraction(m.offset_sdr); push_i32(&mut v, n as i32); push_u32(&mut v, d);
        let (n, d) = fraction(m.offset_hdr); push_i32(&mut v, n as i32); push_u32(&mut v, d);
    }
    v
}

fn app1_xmp(xml: &str) -> Vec<u8> {
    let mut payload = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
    payload.extend_from_slice(xml.as_bytes());
    let mut seg = vec![0xFF, 0xE1];
    let len = payload.len() + 2;
    seg.extend_from_slice(&(len as u16).to_be_bytes());
    seg.extend_from_slice(&payload);
    seg
}

fn app2_iso(payload: &[u8]) -> Vec<u8> {
    let mut body = b"urn:iso:std:iso:ts:21496:-1\0".to_vec();
    body.extend_from_slice(payload);
    let mut seg = vec![0xFF, 0xE2];
    let len = body.len() + 2;
    seg.extend_from_slice(&(len as u16).to_be_bytes());
    seg.extend_from_slice(&body);
    seg
}

fn xmp_primary(secondary_size: usize) -> String {
    format!(
        concat!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"Adobe XMP Core 5.1.2\">",
            "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
            "<rdf:Description rdf:about=\"\" xmlns:Container=\"http://ns.google.com/photos/1.0/container/\" ",
            "xmlns:Item=\"http://ns.google.com/photos/1.0/container/item/\" ",
            "xmlns:hdrgm=\"http://ns.adobe.com/hdr-gain-map/1.0/\" hdrgm:Version=\"1.0\">",
            "<Container:Directory><rdf:Seq>",
            "<rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Semantic=\"Primary\" Item:Mime=\"image/jpeg\"/></rdf:li>",
            "<rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Semantic=\"GainMap\" Item:Mime=\"image/jpeg\" Item:Length=\"{}\"/></rdf:li>",
            "</rdf:Seq></Container:Directory></rdf:Description></rdf:RDF></x:xmpmeta>"
        ),
        secondary_size
    )
}

fn xmp_secondary(m: &Meta) -> String {
    format!(
        concat!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"Adobe XMP Core 5.1.2\">",
            "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
            "<rdf:Description rdf:about=\"\" xmlns:hdrgm=\"http://ns.adobe.com/hdr-gain-map/1.0/\" ",
            "hdrgm:Version=\"1.0\" hdrgm:GainMapMin=\"{:.8}\" hdrgm:GainMapMax=\"{:.8}\" hdrgm:Gamma=\"{:.4}\" ",
            "hdrgm:OffsetSDR=\"{:.8}\" hdrgm:OffsetHDR=\"{:.8}\" hdrgm:HDRCapacityMin=\"{:.8}\" ",
            "hdrgm:HDRCapacityMax=\"{:.8}\" hdrgm:BaseRenditionIsHDR=\"False\"/>",
            "</rdf:RDF></x:xmpmeta>"
        ),
        m.log_min, m.log_max, m.gamma, m.offset_sdr, m.offset_hdr, m.log_cap_min, m.log_cap_max
    )
}

fn mpf_payload(primary_size: u32, secondary_size: u32, secondary_offset: u32) -> Vec<u8> {
    let mut v = Vec::with_capacity(86);
    v.extend_from_slice(b"MPF\0");
    v.extend_from_slice(&[0x4D, 0x4D, 0x00, 0x2A]); // big-endian TIFF header
    v.extend_from_slice(&8u32.to_be_bytes()); // index IFD offset (relative to TIFF header)
    v.extend_from_slice(&3u16.to_be_bytes());
    // 0xB000 MPFVersion (UNDEFINED, 4)
    v.extend_from_slice(&0xB000u16.to_be_bytes());
    v.extend_from_slice(&7u16.to_be_bytes());
    v.extend_from_slice(&4u32.to_be_bytes());
    v.extend_from_slice(b"0100");
    // 0xB001 NumberOfImages (LONG, 1) = 2
    v.extend_from_slice(&0xB001u16.to_be_bytes());
    v.extend_from_slice(&4u16.to_be_bytes());
    v.extend_from_slice(&1u32.to_be_bytes());
    v.extend_from_slice(&2u32.to_be_bytes());
    // 0xB002 MPEntry (UNDEFINED, 32) at offset 50 from TIFF header
    v.extend_from_slice(&0xB002u16.to_be_bytes());
    v.extend_from_slice(&7u16.to_be_bytes());
    v.extend_from_slice(&32u32.to_be_bytes());
    v.extend_from_slice(&50u32.to_be_bytes());
    // Attribute IFD offset = 0
    v.extend_from_slice(&0u32.to_be_bytes());
    // Primary entry: JPEG | TypePrimary
    v.extend_from_slice(&0x0003_0000u32.to_be_bytes());
    v.extend_from_slice(&primary_size.to_be_bytes());
    v.extend_from_slice(&0u32.to_be_bytes());
    v.extend_from_slice(&[0u8; 4]);
    // Secondary entry: JPEG
    v.extend_from_slice(&0u32.to_be_bytes());
    v.extend_from_slice(&secondary_size.to_be_bytes());
    v.extend_from_slice(&secondary_offset.to_be_bytes());
    v.extend_from_slice(&[0u8; 4]);
    debug_assert_eq!(v.len(), 86);
    v
}

/// Split the base JPEG into JFIF, marker segments before SOS, and SOS..EOI.
fn split_jpeg(data: &[u8]) -> Result<(Vec<u8>, Vec<u8>, Vec<u8>), String> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 { return Err("基础 JPEG 无效".into()); }
    let mut i = 2usize;
    let mut jfif = vec![];
    let mut body = vec![];
    while i + 1 < data.len() {
        if data[i] != 0xFF { return Err("JPEG 标记结构损坏".into()); }
        while i + 1 < data.len() && data[i + 1] == 0xFF { i += 1; }
        let marker = data[i + 1];
        let seg_start = i;
        i += 2;
        if marker == 0xD9 { return Err("JPEG 在 SOS 之前遇到了 EOI".into()); }
        if marker == 0xDA {
            return Ok((jfif, body, data[seg_start..].to_vec()));
        }
        if marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            body.extend_from_slice(&[0xFF, marker]);
            continue;
        }
        if i + 2 > data.len() { return Err("JPEG 段被截断".into()); }
        let len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
        if len < 2 || i + len > data.len() { return Err("JPEG 段长度超出文件".into()); }
        let seg = &data[seg_start..i + len];
        if marker == 0xE0 && jfif.is_empty() {
            jfif = seg.to_vec();
        } else if !(marker == 0xFE || (0xE0..=0xEF).contains(&marker)) {
            body.extend_from_slice(seg);
        }
        i += len;
    }
    Err("JPEG 中找不到 SOS".into())
}

/// Compose a JPEG Ultra HDR file from an SDR base and an HDR reference.
pub fn compose_jpeg(
    settings: &Settings,
    sdr: &Path,
    hdr: &Path,
    output: &Path,
    p: &ComposeParams,
    log: &mut dyn FnMut(String),
) -> Result<(), String> {
    let tmp = settings.cache_root().join(format!("uhdr-{}-{}", std::process::id(), engine_unique()));
    fs::create_dir_all(&tmp).map_err(|e| format!("无法创建临时目录：{e}"))?;
    let result = compose_jpeg_inner(settings, sdr, hdr, output, p, &tmp, log);
    let _ = fs::remove_dir_all(&tmp);
    result
}

fn engine_unique() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(1);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    t ^ N.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

fn compose_jpeg_inner(
    settings: &Settings,
    sdr: &Path,
    hdr: &Path,
    output: &Path,
    p: &ComposeParams,
    tmp: &Path,
    log: &mut dyn FnMut(String),
) -> Result<(), String> {
    let meta_lower = p.metadata.to_lowercase();
    let write_xmp = meta_lower == "xmp" || meta_lower == "both";
    let write_iso = meta_lower == "iso" || meta_lower == "both";
    if !write_xmp && !write_iso { return Err("元数据承载必须为 iso、xmp 或 both".into()); }
    if write_xmp && !write_iso && p.multichannel {
        return Err("XMP hdrgm 只能表达单通道增益；请关闭「RGB 多通道」或选择 ISO 21496-1 / 两者".into());
    }
    let sdr_info = engine::probe(settings, sdr)?;
    let hdr_info = engine::probe(settings, hdr)?;
    log(format!("SDR 底图：{}×{} · {} 位深 {}", sdr_info.width, sdr_info.height, sdr_info.pix_fmt, sdr_info.bit_depth));
    log(format!("HDR 参考：{}×{} · {} · transfer={}", hdr_info.width, hdr_info.height, hdr_info.pix_fmt, if hdr_info.color_transfer.is_empty() { "unknown" } else { &hdr_info.color_transfer }));
    let base = decode_rgb16(settings, sdr, tmp, "base")?;
    let mut hdr_img = decode_rgb16(settings, hdr, tmp, "hdr")?;
    if hdr_img.width != base.width || hdr_img.height != base.height {
        log(format!("HDR 参考尺寸不同，按底图尺寸 {}×{} 重采样（Triangle 滤波）", base.width, base.height));
        hdr_img.rgb16 = image::imageops::resize(&hdr_img.rgb16, base.width, base.height, FilterType::Triangle);
        hdr_img.width = base.width;
        hdr_img.height = base.height;
    }
    let (w, h) = (base.width as usize, base.height as usize);
    let n = w * h;
    let off = OFFSET;
    let mut base_lin = vec![0.0f64; n * 3];
    let mut hdr_lin = vec![0.0f64; n * 3];
    let transfer = p.hdr_transfer.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| hdr_info.color_transfer.clone());
    for i in 0..n {
        for c in 0..3 {
            let b = base.rgb16.get_pixel((i % w) as u32, (i / w) as u32)[c] as f64 / 65535.0;
            let d = hdr_img.rgb16.get_pixel((i % w) as u32, (i / w) as u32)[c] as f64 / 65535.0;
            base_lin[i * 3 + c] = linear_from_encoded(b, "", true);
            hdr_lin[i * 3 + c] = linear_from_encoded(d, &transfer, false);
        }
    }
    // Determine HDR capacity (max boost relative to SDR white, 203 nits).
    let mut content_boost = 1.0f64;
    for i in 0..n {
        for c in 0..3 {
            let e = base_lin[i * 3 + c].max(0.0);
            let hv = hdr_lin[i * 3 + c].max(0.0);
            let r = (hv + off) / (e + off);
            if r.is_finite() && r > content_boost { content_boost = r; }
        }
    }
    let peak_nits = p.peak_nits.filter(|v| *v > 0).unwrap_or_else(|| (content_boost * SDR_WHITE_NITS).round().clamp(203.0, 10000.0) as u32);
    let max_boost = (peak_nits as f64 / SDR_WHITE_NITS).clamp(1.0, 49.27);
    let log_max = max_boost.log2();
    if log_max < 0.002 {
        let sample_base: Vec<u16> = base.rgb16.pixels().take(2).flat_map(|p| p.0).collect();
        let sample_hdr: Vec<u16> = hdr_img.rgb16.pixels().take(2).flat_map(|p| p.0).collect();
        return Err(format!(
            "HDR 参考图相对 SDR 底图没有可用增益（提升峰值亮度或换用更亮的 HDR 参考图）[boost={content_boost:.4}, base16={sample_base:?}, hdr16={sample_hdr:?}, transfer={transfer}]"
        ));
    }
    let auto_note = if p.peak_nits.is_none() { "auto" } else { "manual" };
    log(format!("HDR 容量：{:.3}× SDR 白点（{:.1} log2 boost）· 峰值 {} nit（{} / 203 nit）", max_boost, log_max, peak_nits, auto_note));
    // Normalised gain map (0..1 log domain), per pixel/channel.
    let mut gain_f = vec![[0.0f32; 3]; n];
    for i in 0..n {
        let mut max_ch = 0.0f64;
        for c in 0..3 {
            let e = base_lin[i * 3 + c].max(0.0);
            let hv = hdr_lin[i * 3 + c].max(0.0);
            let g = (((hv + off) / (e + off)).ln() / max_boost.ln()).clamp(0.0, 1.0);
            gain_f[i][c] = g as f32;
            max_ch = max_ch.max(g);
        }
        if !p.multichannel { gain_f[i] = [max_ch as f32; 3]; }
    }
    // Downsample in normalised space, then quantise to 8-bit.
    let factor = p.downsample.max(1).min(16) as usize;
    let gw = (w + factor - 1) / factor;
    let gh = (h + factor - 1) / factor;
    let mut gain_u8 = vec![0u8; gw * gh * 3];
    for gy in 0..gh {
        for gx in 0..gw {
            let mut sum = [0.0f64; 3];
            let mut cnt = 0usize;
            for dy in 0..factor {
                let y = gy * factor + dy;
                if y >= h { break; }
                for dx in 0..factor {
                    let x = gx * factor + dx;
                    if x >= w { break; }
                    let i = y * w + x;
                    for c in 0..3 { sum[c] += gain_f[i][c] as f64; }
                    cnt += 1;
                }
            }
            let cnt = cnt.max(1) as f64;
            for c in 0..3 {
                let g = (sum[c] / cnt).clamp(0.0, 1.0);
                gain_u8[(gy * gw + gx) * 3 + c] = (g * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8;
            }
        }
    }
    // Encode gain map JPEG.
    let mut gm_jpeg: Vec<u8> = Vec::new();
    {
        let mut enc = JpegEncoder::new_with_quality(&mut gm_jpeg, p.gain_quality.clamp(1, 100));
        if p.multichannel {
            enc.encode(&gain_u8, gw as u32, gh as u32, ExtendedColorType::Rgb8).map_err(|e| format!("增益图 JPEG 编码失败：{e}"))?;
        } else {
            let buf: Vec<u8> = (0..gw * gh).map(|i| gain_u8[i * 3]).collect();
            enc.encode(&buf, gw as u32, gh as u32, ExtendedColorType::L8).map_err(|e| format!("增益图 JPEG 编码失败：{e}"))?;
        }
    }
    log(format!("增益图：{}×{} · {} · JPEG q={} · {} 字节", gw, gh, if p.multichannel { "RGB 三通道" } else { "灰度" }, p.gain_quality, gm_jpeg.len()));
    // Encode base SDR JPEG with the same q:v mapping as the main converter.
    let base_jpg = tmp.join("base.jpg");
    let qv = (2.0 + (100 - p.base_quality.clamp(1, 100)) as f64 * 29.0 / 100.0).round().clamp(2.0, 31.0);
    let mut cmd = std::process::Command::new(settings.ffmpeg());
    cmd.args(["-y", "-hide_banner", "-v", "error", "-i"]).arg(sdr)
        .args(["-frames:v", "1", "-q:v", &qv.to_string(), "-pix_fmt", "yuvj420p"]).arg(&base_jpg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| format!("无法运行 FFmpeg 编码底图 JPEG：{e}"))?;
    if !out.status.success() { return Err(format!("底图 JPEG 编码失败：{}", String::from_utf8_lossy(&out.stderr).trim())); }
    let base_bytes = fs::read(&base_jpg).map_err(|e| e.to_string())?;
    let (jfif, body, sos) = split_jpeg(&base_bytes)?;
    if p.base_gamut != "srgb" {
        log("⚠ 底图色域 Rec.2020：本构建未改写底图原色，元数据按基础色域携带".into());
    }
    let meta = Meta {
        log_min: 0.0,
        log_max,
        gamma: 1.0,
        offset_sdr: off,
        offset_hdr: off,
        log_cap_min: 0.0,
        log_cap_max: log_max,
        multichannel: p.multichannel,
    };
    // Build secondary image: SOI + (XMP APP1) + (ISO APP2) + gain JPEG minus SOI.
    let mut secondary = vec![0xFF, 0xD8];
    if write_xmp { secondary.extend_from_slice(&app1_xmp(&xmp_secondary(&meta))); }
    if write_iso { secondary.extend_from_slice(&app2_iso(&iso_payload(&meta))); }
    if gm_jpeg.len() < 4 || gm_jpeg[0] != 0xFF || gm_jpeg[1] != 0xD8 { return Err("增益图 JPEG 缺少 SOI".into()); }
    secondary.extend_from_slice(&gm_jpeg[2..]);
    let secondary_size = secondary.len() as u32;
    // Build primary prefix (SOI + JFIF + XMP + ISO version-only).
    let mut prefix = vec![0xFF, 0xD8];
    prefix.extend_from_slice(&jfif);
    if write_xmp { prefix.extend_from_slice(&app1_xmp(&xmp_primary(secondary_size as usize))); }
    if write_iso { prefix.extend_from_slice(&app2_iso(&[0, 0, 0, 0])); }
    // MPF offsets are relative to the TIFF header that starts after the
    // 2-byte APP2 marker, 2-byte length and "MPF\0" signature. `pos` is the
    // number of bytes written before the MPF marker, so it includes all
    // marker segments (DQT/SOF/DHT) that precede MPF.
    let pos = (prefix.len() + body.len()) as u32;
    let mpf_len = 2u32 + 86u32; // length field value (itself + payload)
    let primary_size_pre = pos as usize + 2 + mpf_len as usize + sos.len();
    let primary_size = primary_size_pre as u32;
    let secondary_offset = primary_size - pos - 8;
    let mpf = mpf_payload(primary_size, secondary_size, secondary_offset);
    let mut mpf_seg = vec![0xFF, 0xE2];
    mpf_seg.extend_from_slice(&((mpf.len() + 2) as u16).to_be_bytes());
    mpf_seg.extend_from_slice(&mpf);
    let mut out_bytes = Vec::with_capacity(primary_size_pre + secondary.len());
    out_bytes.extend_from_slice(&prefix);
    out_bytes.extend_from_slice(&body);
    out_bytes.extend_from_slice(&mpf_seg);
    out_bytes.extend_from_slice(&sos);
    debug_assert_eq!(out_bytes.len(), primary_size as usize);
    out_bytes.extend_from_slice(&secondary);
    // Atomic write (temp beside destination).
    if let Some(parent) = output.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    let tmp_out = output.with_file_name(format!(".{}.tmp", output.file_name().unwrap_or_default().to_string_lossy()));
    fs::write(&tmp_out, &out_bytes).map_err(|e| format!("无法写入输出：{e}"))?;
    fs::rename(&tmp_out, output).map_err(|e| { let _ = fs::remove_file(&tmp_out); format!("无法写入最终输出：{e}") })?;
    log(format!("Ultra HDR 已写入：{}（{} 字节；XMP={} ISO={} MPF=2 图）", output.display(), out_bytes.len(), write_xmp, write_iso));
    Ok(())
}
