use ffmpegpictureui_rs::engine::JobEvent;
use ffmpegpictureui_rs::model::Options;
use ffmpegpictureui_rs::native::{self, HostCompose};
use ffmpegpictureui_rs::settings::Settings;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc};

fn work_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target").join("native-test");
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn make_png(dir: &Path) -> PathBuf {
    let p = dir.join("src.png");
    if !p.exists() {
        let st = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x240:rate=1", "-frames:v", "1"])
            .arg(&p).status().expect("ffmpeg");
        assert!(st.success());
    }
    p
}

fn make_jpg(dir: &Path) -> PathBuf {
    let p = dir.join("src.jpg");
    if !p.exists() {
        let st = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=160x120:rate=1", "-frames:v", "1", "-q:v", "3"])
            .arg(&p).status().expect("ffmpeg");
        assert!(st.success());
    }
    p
}

fn make_clip(dir: &Path) -> PathBuf {
    let p = dir.join("clip.mp4");
    if !p.exists() {
        let st = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=8", "-t", "0.75", "-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .arg(&p).status().expect("ffmpeg");
        assert!(st.success());
    }
    p
}

fn run_native(input: &Path, output: &Path, options: &Options) -> (Result<(), String>, Vec<String>) {
    let settings = Settings::default();
    let (tx, rx) = mpsc::channel();
    let res = native::run_convert(&settings, input, output, None, options, false, &AtomicBool::new(false), &tx);
    drop(tx);
    let mut logs = vec![];
    while let Ok(ev) = rx.try_recv() {
        if let JobEvent::Log(line) = ev { logs.push(line); }
    }
    (res, logs)
}

fn codec_of(path: &Path) -> String {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=codec_name", "-of", "default=nw=1:nk=1"])
        .arg(path).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn crc32(data: &[u8]) -> u32 {
    let mut c: u32 = 0xFFFF_FFFF;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn add_png_cicp(src: &Path, dst: &Path, cicp: [u8; 4]) {
    let d = fs::read(src).unwrap();
    let mut out = d[..8].to_vec();
    let mut i = 8usize;
    let mut inserted = false;
    let make_chunk = |ty: &[u8; 4], payload: &[u8]| -> Vec<u8> {
        let mut v = (payload.len() as u32).to_be_bytes().to_vec();
        v.extend_from_slice(ty);
        v.extend_from_slice(payload);
        let mut crc_in = ty.to_vec();
        crc_in.extend_from_slice(payload);
        v.extend_from_slice(&crc32(&crc_in).to_be_bytes());
        v
    };
    while i < d.len() {
        let ln = u32::from_be_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]) as usize;
        let ty = &d[i + 4..i + 8];
        if ty == b"IDAT" && !inserted {
            out.extend_from_slice(&make_chunk(b"cICP", &cicp));
            inserted = true;
        }
        out.extend_from_slice(&d[i..i + 12 + ln]);
        i += 12 + ln;
    }
    fs::write(dst, out).unwrap();
}

#[test]
fn native_host_selfcheck_finds_every_bundled_tool() {
    assert!(native::available(), "engine host missing; run engine-host build + stage engine/");
    let s = native::selfcheck(&Settings::default()).expect("selfcheck");
    assert!(s.plan.replace('\\', "/").ends_with("engine/PLAN"), "plan={}", s.plan);
    assert!(!s.ffmpeg.is_empty(), "ffmpeg dir not resolved");
    assert!(s.cjxl && s.djxl && s.cjpegli && s.jxr && s.exiftool && s.dngtool, "missing tool: {s:?}");
}

#[test]
fn native_color_engine_icc_and_preview_are_used() {
    let dir = work_dir();
    let input = make_png(&dir);
    let output = dir.join("native-advanced.jpg");
    let _ = fs::remove_file(&output);
    let mut o = Options::default();
    o.set_format("jpg");
    o.use_advanced_color = true;
    o.color_space = "Display P3".into();
    o.color_primaries = "smpte432".into();
    o.color_trc = "iec61966-2-1".into();
    o.color_matrix = "bt709".into();
    let (res, logs) = run_native(&input, &output, &o);
    let joined = logs.join("\n");
    assert!(res.is_ok(), "native advanced failed: {:?}\n{joined}", res.err());
    assert!(output.is_file());
    assert!(joined.contains("[色彩引擎]"), "original colour engine did not run:\n{joined}");
    assert!(joined.contains("ICC"), "ICC delivery log missing:\n{joined}");
    let bytes = fs::read(&output).unwrap();
    assert!(bytes.windows(11).any(|w| w == b"ICC_PROFILE"), "no ICC_PROFILE segment in JPEG");
    // Exact preview comes from the original engine when available.
    let pv = native::preview(&Settings::default(), &input, &output, None, &o, false);
    match pv {
        Some(Ok(cmd)) => assert!(cmd.contains("ffmpeg") || cmd.contains("iccgen"), "preview={cmd}"),
        Some(Err(e)) => panic!("native preview error: {e}"),
        None => panic!("native preview returned nothing"),
    }
}

#[test]
fn native_cjxl_cjpegli_entropy_and_formats() {
    let dir = work_dir();
    let png = make_png(&dir);
    let jpg = make_jpg(&dir);
    // JPEG LI backend (cjpegli)
    let out = dir.join("native-cjpegli.jpg");
    let _ = fs::remove_file(&out);
    let mut o = Options::default();
    o.set_format("jpg");
    o.jpeg_encoder = "Cjpegli".into();
    o.quality = 88;
    let (res, logs) = run_native(&png, &out, &o);
    assert!(res.is_ok(), "cjpegli failed: {:?}\n{}", res.err(), logs.join("\n"));
    assert_eq!(codec_of(&out), "mjpeg");
    // CJXL backend on JPEG input (lossless JPEG repack)
    let out_jxl = dir.join("native-cjxl.jxl");
    let _ = fs::remove_file(&out_jxl);
    let mut oj = Options::default();
    oj.set_format("jxl");
    oj.jxl_encoder_cjxl = true;
    oj.jxl_lossless_jpeg = true;
    oj.lossless = true;
    let (res, logs) = run_native(&jpg, &out_jxl, &oj);
    assert!(res.is_ok(), "cjxl failed: {:?}\n{}", res.err(), logs.join("\n"));
    assert_eq!(codec_of(&out_jxl), "jpegxl");
    // Entropy-only (jpegtran)
    let out_ent = dir.join("native-entropy.jpg");
    let _ = fs::remove_file(&out_ent);
    let mut oe = Options::default();
    oe.set_format("jpg");
    oe.jpeg_encoder = "EntropyOnly".into();
    oe.jpeg_entropy_level = "Basic".into();
    let (res, logs) = run_native(&jpg, &out_ent, &oe);
    assert!(res.is_ok(), "entropy-only failed: {:?}\n{}", res.err(), logs.join("\n"));
    assert!(out_ent.is_file());
    // JXR via JxrEncApp
    let out_jxr = dir.join("native.jxr");
    let _ = fs::remove_file(&out_jxr);
    let mut ox = Options::default();
    ox.set_format("jxr");
    let (res, logs) = run_native(&png, &out_jxr, &ox);
    assert!(res.is_ok(), "jxr failed: {:?}\n{}", res.err(), logs.join("\n"));
    assert!(out_jxr.is_file());
    // AVIF + JXL (libjxl) + PNG oxipng + WebP + TIFF + GIF + BMP smoke.
    for (fmt, tweak) in [
        ("png", 0u8), ("webp", 1), ("avif", 2), ("jxl", 3), ("tiff", 4), ("gif", 5), ("bmp", 6),
    ] {
        let out = dir.join(format!("native-smoke.{fmt}"));
        let _ = fs::remove_file(&out);
        let mut oo = Options::default();
        oo.set_format(fmt);
        if let Some(exp) = match fmt { "avif" => Some("av1"), "jxl" => Some("jpegxl"), "webp" => Some("webp"), "tiff" => Some("tiff"), "gif" => Some("gif"), "bmp" => Some("bmp"), "png" => Some("png"), _ => None } {
            oo.quality = 70;
            let (res, logs) = run_native(&png, &out, &oo);
            assert!(res.is_ok(), "format {fmt} failed: {:?}\n{}", res.err(), logs.join("\n"));
            assert_eq!(codec_of(&out), exp, "format {fmt}");
        }
        let _ = tweak;
    }
}

#[test]
fn native_gainmap_compose_jpeg_and_avif() {
    let dir = work_dir();
    let base = dir.join("gm-base.png");
    let hdr = dir.join("gm-hdr.png");
    // A textured 320x240 pair so the AVIF gain-map item stays above the original
    // decoder's 100-byte self-check floor (a smooth 160x120 gradient compresses
    // to an 89-byte gain map and is correctly rejected by the original engine).
    let st = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x240:rate=1", "-frames:v", "1", "-pix_fmt", "rgb24"])
        .arg(&base).status().unwrap();
    assert!(st.success());
    let hdr_raw = dir.join("gm-hdr-raw.png");
    let st = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x240:rate=1", "-vf", "eq=gamma=2.2:brightness=0.08", "-frames:v", "1", "-pix_fmt", "rgb48be"])
        .arg(&hdr_raw).status().unwrap();
    assert!(st.success());
    // PQ / BT.2020 via PNG cICP: primaries=9, transfer=16, matrix=0, full range=1.
    add_png_cicp(&hdr_raw, &hdr, [9, 16, 0, 1]);
    let probed = Command::new(ffmpegpictureui_rs::settings::Settings::default().ffprobe())
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=color_transfer", "-of", "default=nw=1:nk=1"]).arg(&hdr).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&probed.stdout).trim(), "smpte2084", "HDR fixture is not tagged PQ");
    for (fmt, enc) in [("jpg", "cjpegli"), ("jpg", "mjpeg"), ("avif", "libaom-av1"), ("jxl", "cjxl")] {
        let out = dir.join(format!("native-gm-{enc}.{fmt}"));
        let _ = fs::remove_file(&out);
        let mut logs = vec![];
        let spec = HostCompose {
            sdr_path: base.to_string_lossy().to_string(),
            hdr_path: hdr.to_string_lossy().to_string(),
            output_path: out.to_string_lossy().to_string(),
            format: fmt.into(),
            encoder: enc.into(),
            metadata: "iso".into(),
            base_quality: 88,
            gain_quality: 75,
            peak_nits: 1000,
            multi_channel: true,
            downsample: 2,
            base_gamut: "srgb".into(),
        };
        let res = native::run_compose(&Settings::default(), &spec, &AtomicBool::new(false), &mut |line| logs.push(line));
        assert!(res.is_ok(), "compose {fmt}/{enc} failed: {:?}\n{}", res.err(), logs.join("\n"));
        assert!(out.is_file() && fs::metadata(&out).unwrap().len() > 500, "empty compose output");
        assert!(logs.join("\n").contains("[GainMap合成]"), "missing compose logs");
        let bytes = fs::read(&out).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"MPF\0") || fmt != "jpg", "JPEG Ultra HDR MPF missing");
    }
}

#[test]
fn native_colour_engine_writes_png_cicp_icc_and_container_delivery() {
    let dir = work_dir();
    let input = make_png(&dir);
    // 16-bit PNG, BT.2020 PQ target: original engine + PngCicpService + managed ICC writer.
    let png_out = dir.join("colour-png.png");
    let _ = fs::remove_file(&png_out);
    let mut o = Options::default();
    o.set_format("png");
    o.bit_depth = "16".into();
    o.use_advanced_color = true;
    o.color_space = "BT.2020 PQ".into();
    o.color_primaries = "bt2020".into();
    o.color_trc = "smpte2084".into();
    o.color_matrix = "bt2020nc".into();
    o.png_optimizer = "max".into();
    let (res, logs) = run_native(&input, &png_out, &o);
    let joined = logs.join("\n");
    assert!(res.is_ok(), "PNG colour native failed: {:?}\n{joined}", res.err());
    let bytes = fs::read(&png_out).unwrap();
    assert!(bytes.windows(4).any(|w| w == b"cICP"), "PNG cICP chunk missing\n{joined}");
    assert!(joined.contains("[色彩引擎]") || joined.contains("[色彩"), "managed colour engine not visible in log");
    assert!(joined.contains("[pngopt]"), "oxipng post-processing did not run:\n{joined}");
    // WebP colour-managed (ICCP chunk) with P3 sRGB transfer target.
    let webp_out = dir.join("colour-webp.webp");
    let _ = fs::remove_file(&webp_out);
    let mut w = Options::default();
    w.set_format("webp");
    w.use_advanced_color = true;
    w.color_space = "Display P3".into();
    w.color_primaries = "smpte432".into();
    w.color_trc = "iec61966-2-1".into();
    w.color_matrix = "bt709".into();
    let (res, logs) = run_native(&input, &webp_out, &w);
    let joined = logs.join("\n");
    assert!(res.is_ok(), "WebP colour native failed: {:?}\n{joined}", res.err());
    let wb = fs::read(&webp_out).unwrap();
    assert!(wb.windows(4).any(|w| w == b"ICCP"), "WebP ICCP chunk missing\n{joined}");
    // AVIF 10-bit, Display P3: dual ICC + CICP delivery.
    let avif_out = dir.join("colour-avif.avif");
    let _ = fs::remove_file(&avif_out);
    let mut a = Options::default();
    a.set_format("avif");
    a.encoder = "libaom-av1".into();
    a.avif_cpu_used = 8;
    a.quality = 62;
    a.bit_depth = "10".into();
    a.use_advanced_color = true;
    a.color_space = "Display P3".into();
    a.color_primaries = "smpte432".into();
    a.color_trc = "iec61966-2-1".into();
    a.color_matrix = "bt709".into();
    let (res, logs) = run_native(&input, &avif_out, &a);
    let joined = logs.join("\n");
    assert!(res.is_ok(), "AVIF colour native failed: {:?}\n{joined}", res.err());
    let ab = fs::read(&avif_out).unwrap();
    assert!(ab.windows(4).any(|w| w == b"colr"), "AVIF colr missing\n{joined}");
    assert!(joined.contains("CICP"), "AVIF CICP decision missing:\n{joined}");
    // AVIF under the Carry strategy: carry/generate ICC and keep CICP alongside it.
    // AVIF under Carry needs a source that already carries colour information.
    // First produce a Display-P3 JPEG with the managed ICC writer, then carry it
    // into AVIF (ICC + CICP dual delivery).
    let p3src = dir.join("carry-src-p3.jpg");
    let _ = fs::remove_file(&p3src);
    let mut pre = Options::default();
    pre.set_format("jpg");
    pre.use_advanced_color = true;
    pre.color_space = "Display P3".into();
    pre.color_primaries = "smpte432".into();
    pre.color_trc = "iec61966-2-1".into();
    pre.color_matrix = "bt709".into();
    let (res, logs) = run_native(&input, &p3src, &pre);
    assert!(res.is_ok(), "P3 source generation failed: {:?}\n{}", res.err(), logs.join("\n"));
    let carry_out = dir.join("colour-avif-carry.avif");
    let _ = fs::remove_file(&carry_out);
    let mut c = a.clone();
    c.color_strategy = "Carry".into();
    c.color_space = "auto".into();
    c.color_primaries = "auto".into();
    c.color_trc = "auto".into();
    c.color_matrix = "auto".into();
    let (res, logs) = run_native(&p3src, &carry_out, &c);
    let joined = logs.join("\n");
    assert!(res.is_ok(), "AVIF Carry native failed: {:?}\n{joined}", res.err());
    let cb = fs::read(&carry_out).unwrap();
    assert!(cb.windows(4).any(|w| w == b"colr"), "AVIF Carry colr missing\n{joined}");
    assert!(cb.windows(4).any(|w| w == b"acsp") || joined.contains("ICC"), "AVIF Carry ICC delivery missing\n{joined}");
}

#[test]
fn native_single_image_gainmap_uses_original_gainmap_engine() {
    let dir = work_dir();
    let hdr_raw = dir.join("single-gm-hdr-raw.png");
    let hdr = dir.join("single-gm-hdr.png");
    let st = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x240:rate=1", "-vf", "eq=gamma=2.2:brightness=0.08", "-frames:v", "1", "-pix_fmt", "rgb48be"])
        .arg(&hdr_raw).status().unwrap();
    assert!(st.success());
    add_png_cicp(&hdr_raw, &hdr, [9, 16, 0, 1]);
    let output = dir.join("native-single-gainmap.jpg");
    let _ = fs::remove_file(&output);
    let mut o = Options::default();
    o.set_format("jpg");
    o.use_advanced_color = true;
    o.color_space = "BT.2020 PQ".into();
    o.color_primaries = "bt2020".into();
    o.color_trc = "smpte2084".into();
    o.color_matrix = "bt2020nc".into();
    o.gainmap_enable = true;
    o.gainmap_type = "rgb".into();
    o.gainmap_metadata = "iso".into();
    o.gainmap_downsample = 2;
    o.gainmap_nits = 1000;
    o.gainmap_quality = 80;
    o.quality = 85;
    let (res, logs) = run_native(&hdr, &output, &o);
    let joined = logs.join("\n");
    assert!(res.is_ok(), "native single-image GainMap failed: {:?}\n{joined}", res.err());
    let bytes = fs::read(&output).unwrap();
    assert!(bytes.windows(4).any(|w| w == b"MPF\0"), "single-image GainMap did not produce MPF container:\n{joined}");
    assert!(joined.contains("[GainMap]"), "original GainMap engine logs missing:\n{joined}");
}
