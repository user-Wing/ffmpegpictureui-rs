use ffmpegpictureui_rs::engine::{self, JobEvent};
use ffmpegpictureui_rs::model::Options;
use ffmpegpictureui_rs::settings::Settings;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc};

fn work_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target").join("test-media");
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn ffmpeg() -> String {
    Settings::default().ffmpeg().to_string_lossy().to_string()
}

fn make_png(dir: &Path) -> PathBuf {
    let p = dir.join("src.png");
    if !p.exists() {
        let st = Command::new(ffmpeg())
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x240:rate=1", "-frames:v", "1"])
            .arg(&p).status().expect("ffmpeg available");
        assert!(st.success(), "could not create source PNG");
    }
    p
}

fn make_clip(dir: &Path) -> PathBuf {
    let p = dir.join("clip.mp4");
    if !p.exists() {
        let st = Command::new(ffmpeg())
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=8", "-t", "0.75", "-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .arg(&p).status().expect("ffmpeg available");
        assert!(st.success(), "could not create source clip");
    }
    p
}

fn run(settings: &Settings, input: &Path, output: &Path, options: &Options) -> (Result<(), String>, String) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static RUN_ID: AtomicU64 = AtomicU64::new(0);
    let root = work_dir().join(format!("tmp-run-{}-{}", std::process::id(), RUN_ID.fetch_add(1, Ordering::Relaxed)));
    let _ = fs::remove_dir_all(&root);
    let (tx, rx) = mpsc::channel();
    let res = engine::execute(settings, input, output, options, &root, Arc::new(AtomicBool::new(false)), tx);
    let mut logs = vec![];
    while let Ok(ev) = rx.try_recv() {
        if let JobEvent::Log(line) = ev { logs.push(line); }
    }
    (res, logs.join("\n"))
}

fn codec_of(path: &Path) -> String {
    let probe = Settings::default().ffprobe();
    let out = Command::new(probe).args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=codec_name", "-of", "default=nw=1:nk=1"]).arg(path).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn test_format(fmt: &str, tweak: impl FnOnce(&mut Options), expect_codec: &str) {
    let s = Settings::default();
    if s.tool("ffmpeg").is_none() { eprintln!("skip: ffmpeg missing"); return; }
    let dir = work_dir();
    let input = make_png(&dir);
    let output = dir.join(format!("out-{fmt}.{}", engine::encode_ext(fmt)));
    let _ = fs::remove_file(&output);
    let mut o = Options::default();
    o.set_format(fmt);
    tweak(&mut o);
    let (res, logs) = run(&s, &input, &output, &o);
    assert!(res.is_ok(), "format {fmt} failed: {:?}\n{logs}", res.err());
    assert!(output.is_file(), "format {fmt} produced no file");
    assert!(fs::metadata(&output).unwrap().len() > 0);
    let codec = codec_of(&output);
    assert_eq!(codec, expect_codec, "format {fmt} unexpected codec {codec}\nlogs: {logs}");
}

#[test]
fn static_formats_produce_valid_files() {
    test_format("jpg", |_| {}, "mjpeg");
    test_format("png", |o| o.png_optimizer = "off".into(), "png");
    test_format("webp", |o| { o.quality = 80; }, "webp");
    test_format("tiff", |_| {}, "tiff");
    test_format("gif", |o| { o.mode = "static".into(); }, "gif");
    test_format("jxl", |o| { o.jxl_effort = 3; o.quality = 80; }, "jpegxl");
    test_format("avif", |o| { o.encoder = "libsvtav1".into(); o.avif_svt_preset = 12; o.quality = 60; o.chroma = "4:2:0".into(); }, "av1");
}

#[test]
fn libaom_avif_works() {
    let s = Settings::default();
    if s.tool("ffmpeg").is_none() { return; }
    let dir = work_dir();
    let input = make_png(&dir);
    let output = dir.join("out-aom.avif");
    let _ = fs::remove_file(&output);
    let mut o = Options::default();
    o.set_format("avif");
    o.encoder = "libaom-av1".into();
    o.avif_cpu_used = 8;
    o.quality = 55;
    o.bit_depth = "auto".into();
    let (res, logs) = run(&s, &input, &output, &o);
    assert!(res.is_ok(), "libaom failed: {:?}\n{logs}", res.err());
    assert_eq!(codec_of(&output), "av1");
}

#[test]
fn webm_sticker_and_gif_animation_work() {
    let s = Settings::default();
    if s.tool("ffmpeg").is_none() { return; }
    let dir = work_dir();
    let clip = make_clip(&dir);
    // WebM Telegram sticker: 256 KB gate must hold, no audio.
    let out = dir.join("sticker.webm");
    let _ = fs::remove_file(&out);
    let mut o = Options::default();
    o.set_format("webm");
    o.mode = "animation".into();
    o.quality = 52;
    let (res, logs) = run(&s, &clip, &out, &o);
    assert!(res.is_ok(), "webm failed: {:?}\n{logs}", res.err());
    assert!(fs::metadata(&out).unwrap().len() <= 256 * 1024, "webm exceeds 256 KB");
    assert_eq!(codec_of(&out), "vp9");
    // GIF animation
    let out_gif = dir.join("anim.gif");
    let _ = fs::remove_file(&out_gif);
    let mut og = Options::default();
    og.set_format("gif");
    og.mode = "animation".into();
    og.anim_fps = Some(6);
    og.anim_loop = 0;
    let (res, logs) = run(&s, &clip, &out_gif, &og);
    assert!(res.is_ok(), "gif failed: {:?}\n{logs}", res.err());
    assert_eq!(codec_of(&out_gif), "gif");
    // APNG animation
    let out_apng = dir.join("anim.apng.png");
    let _ = fs::remove_file(&out_apng);
    let mut oa = Options::default();
    oa.set_format("apng");
    oa.mode = "animation".into();
    oa.anim_fps = Some(4);
    oa.anim_duration = Some(0.5);
    let (res, logs) = run(&s, &clip, &out_apng, &oa);
    assert!(res.is_ok(), "apng failed: {:?}\n{logs}", res.err());
    assert_eq!(codec_of(&out_apng), "apng");
}

#[test]
fn quality_analysis_reports_metrics() {
    let s = Settings::default();
    let dir = work_dir();
    let input = make_png(&dir);
    let output = dir.join("out-jpg-for-qa.jpg");
    let mut o = Options::default();
    o.set_format("jpg");
    let (res, logs) = run(&s, &input, &output, &o);
    assert!(res.is_ok(), "{logs}");
    let report = engine::analyze_quality(&s, &input, &output).expect("quality analysis");
    assert!(report.contains("SSIM"), "{report}");
    assert!(report.contains("PSNR"), "{report}");
    assert!(!report.contains("—"), "{report}");
}

#[test]
fn output_path_rules_match_original() {
    let mut s = Settings::default();
    let input = PathBuf::from(r"C:\photos\2024\trip\a.jpg");
    let mut o = Options::default();
    assert_eq!(engine::output_path(&input, &s, &o, None), PathBuf::from(r"C:\photos\2024\trip\a.jpg"));
    o.set_format("png");
    assert_eq!(engine::output_path(&input, &s, &o, None), PathBuf::from(r"C:\photos\2024\trip\a.png"));
    s.output_dir = r"C:\out".into();
    s.preserve_structure = true;
    assert_eq!(engine::output_path(&input, &s, &o, Some(Path::new(r"C:\photos"))), PathBuf::from(r"C:\out\photos\2024\trip\a.png"));
    o.set_format("jxl");
    o.append_png_ext = true;
    assert_eq!(engine::output_path(&input, &s, &o, Some(Path::new(r"C:\photos"))), PathBuf::from(r"C:\out\photos\2024\trip\a.jxl.png"));
    assert_eq!(engine::output_path(&input, &s, &o, None), PathBuf::from(r"C:\out\a.jxl.png"));
    let _ = input;
}

#[test]
fn preset_import_and_apply_roundtrip() {
    let mut o = Options::default();
    o.set_format("avif");
    o.quality = 77;
    o.encoder = "libsvtav1".into();
    o.chroma = "4:2:0".into();
    o.bit_depth = "10".into();
    o.avif_svt_preset = 6;
    let p = ffmpegpictureui_rs::model::PresetData::from(&o);
    let json = serde_json::to_string(&p).unwrap();
    // PascalCase keys compatible with the original C# application
    assert!(json.contains("\"Format\":\"avif\""));
    assert!(json.contains("\"EncoderName\":\"libsvtav1\""));
    assert!(json.contains("\"AvifSvtPreset\":6"));
    let back: ffmpegpictureui_rs::model::PresetData = serde_json::from_str(&json).unwrap();
    let mut target = Options::default();
    target.set_format("jpg");
    back.apply_to(&mut target);
    assert_eq!(target.format, "avif");
    assert_eq!(target.quality, 77);
    assert_eq!(target.encoder, "libsvtav1");
    assert_eq!(target.avif_svt_preset, 6);
    assert_eq!(target.bit_depth, "10");
}

#[test]
fn builtin_presets_are_29_and_apply() {
    let list = ffmpegpictureui_rs::presets::builtins();
    assert_eq!(list.len(), 29);
    let mut o = Options::default();
    let jxl = list.iter().find(|p| p.name.contains("JPEG → JXL")).unwrap();
    jxl.data.apply_to(&mut o);
    assert_eq!(o.format, "jxl");
    assert!(o.jxl_encoder_cjxl);
    assert!(o.jxl_lossless_jpeg);
    let mut o2 = Options::default();
    let gif = list.iter().find(|p| p.name.contains("GIF")).unwrap();
    gif.data.apply_to(&mut o2);
    assert_eq!(o2.format, "gif");
    assert_eq!(o2.anim_loop, 0);
    assert_eq!(o2.metadata_mode, "StripAll");
}

fn big_u16(data: &[u8], at: usize) -> u16 { u16::from_be_bytes([data[at], data[at + 1]]) }
fn big_u32(data: &[u8], at: usize) -> u32 { u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) }

#[test]
fn ultrahdr_jpeg_compose_container_and_mpf_are_valid() {
    let s = Settings::default();
    if s.tool("ffmpeg").is_none() { return; }
    let dir = work_dir();
    let base = dir.join("uhdr-base.png");
    let hdr = dir.join("uhdr-hdr.png");
    let mk = |out: &Path, vf: Option<&str>| {
        let mut cmd = Command::new(ffmpeg());
        cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "gradients=size=160x120:c0=0x0a0a0a:c1=0xdedede:x0=0:y0=0:x1=160:y1=120"]);
        if let Some(f) = vf { cmd.args(["-vf", f]); }
        cmd.args(["-frames:v", "1"]).arg(out);
        assert!(cmd.status().unwrap().success());
    };
    mk(&base, None);
    // Clearly brighter HDR reference: FFmpeg eq gamma > 1 lifts mid-tones.
    mk(&hdr, Some("eq=gamma=2.2:brightness=0.08"));
    let output = dir.join("composed-uhdr.jpg");
    let _ = fs::remove_file(&output);
    let params = ffmpegpictureui_rs::ultrahdr::ComposeParams {
        base_quality: 90, gain_quality: 82, peak_nits: None, multichannel: true,
        downsample: 1, metadata: "both".into(), base_gamut: "srgb".into(),
        hdr_transfer: None,
    };
    let mut logs = vec![];
    ffmpegpictureui_rs::ultrahdr::compose_jpeg(&s, &base, &hdr, &output, &params, &mut |l| logs.push(l)).expect("compose");
    let data = fs::read(&output).unwrap();
    assert_eq!(&data[..2], &[0xFF, 0xD8]);
    // Locate MPF APP2
    let mpf_sig = b"MPF\0";
    let mpf_at = data.windows(4).position(|w| w == mpf_sig).expect("MPF signature");
    let tiff = mpf_at + 4;
    assert_eq!(&data[tiff..tiff + 4], &[0x4D, 0x4D, 0x00, 0x2A]);
    let ifd = tiff + big_u32(&data, tiff + 4) as usize;
    assert_eq!(big_u16(&data, ifd), 3);
    let entries_off = tiff + {
        let tag = ifd + 2 + 24;
        assert_eq!(big_u16(&data, tag), 0xB002);
        big_u32(&data, tag + 8) as usize
    };
    let primary_size = big_u32(&data, entries_off + 4);
    let secondary_size = big_u32(&data, entries_off + 16 + 4);
    let secondary_off = big_u32(&data, entries_off + 16 + 8);
    assert_eq!(big_u32(&data, entries_off), 0x0003_0000);
    assert_eq!(big_u32(&data, entries_off + 16), 0);
    let secondary_pos = tiff + secondary_off as usize;
    assert_eq!(primary_size as usize, secondary_pos);
    assert_eq!(big_u32(&data, entries_off + 16), 0);
    assert_eq!(secondary_size as usize, data.len() - secondary_pos);
    assert_eq!(&data[secondary_pos..secondary_pos + 2], &[0xFF, 0xD8]);
    let secondary = &data[secondary_pos..];
    assert!(secondary.windows(28).any(|w| w == b"urn:iso:std:iso:ts:21496:-1\0"));
    assert!(secondary.windows(29).any(|w| w == b"http://ns.adobe.com/xap/1.0/\0"));
    assert!(data.windows(29).any(|w| w == b"http://ns.adobe.com/xap/1.0/\0"));
    assert!(data.windows(28).any(|w| w == b"urn:iso:std:iso:ts:21496:-1\0"));
    assert!(data.windows(16).any(|w| w == b"hdrgm:GainMapMax"));
    // Base JPEG must still be decodable.
    let img = image::load_from_memory(&data).expect("decodable Ultra HDR base JPEG");
    assert_eq!((img.width(), img.height()), (160, 120));
    // XMP-only cannot carry multichannel metadata.
    let mut xmp = params.clone();
    xmp.metadata = "xmp".into();
    assert!(ffmpegpictureui_rs::ultrahdr::compose_jpeg(&s, &base, &hdr, &dir.join("xmp-fail.jpg"), &xmp, &mut |_| {}).is_err());
    xmp.multichannel = false;
    let xmp_out = dir.join("composed-xmp.jpg");
    ffmpegpictureui_rs::ultrahdr::compose_jpeg(&s, &base, &hdr, &xmp_out, &xmp, &mut |_| {}).expect("xmp compose");
    let xdata = fs::read(&xmp_out).unwrap();
    assert!(!xdata.windows(28).any(|w| w == b"urn:iso:std:iso:ts:21496:-1\0"));
    // Peak nit override
    let mut manual = params.clone();
    manual.peak_nits = Some(1000);
    let manual_out = dir.join("composed-manual.jpg");
    ffmpegpictureui_rs::ultrahdr::compose_jpeg(&s, &base, &hdr, &manual_out, &manual, &mut |_| {}).expect("manual peak compose");
    assert!(fs::metadata(&manual_out).unwrap().len() > 1000);
    eprintln!("{}", logs.join("\n"));
}

fn exiftool_settings() -> Option<Settings> {
    let mut s = Settings::default();
    let known = [r"C:\PortableSoft\AREN-Renamer\exiftool.exe"];
    let path = known.iter().map(PathBuf::from).find(|p| p.is_file()).or_else(|| s.tool("exiftool"))?;
    s.tool_paths.insert("exiftool".into(), path.to_string_lossy().to_string());
    Some(s)
}

#[test]
fn exiftool_metadata_read_write_and_engine_steps() {
    let Some(s) = exiftool_settings() else { eprintln!("skip: exiftool not installed"); return; };
    if s.tool("ffmpeg").is_none() { return; }
    let dir = work_dir();
    let src = make_png(&dir);
    let meta_file = dir.join("meta-test.jpg");
    let mut o = Options::default();
    o.set_format("jpg");
    let (res, logs) = run(&s, &src, &meta_file, &o);
    assert!(res.is_ok(), "{logs}");
    // Seed metadata with exiftool directly.
    let exif = s.tool("exiftool").unwrap();
    let argfile = dir.join("seed-meta.args");
    fs::write(&argfile, format!(
        "-overwrite_original\n-charset\nexif=UTF8\n-Title=旧标题\n-Artist=测试作者\n-Make=TestCam\n-Model=TestModel\n-GPSLatitude=31.2\n-GPSLatitudeRef=N\n-DateTimeOriginal=2024:01:02 03:04:05\n{}\n",
        meta_file.display()
    )).unwrap();
    let st = Command::new(&exif).args(["-charset", "filename=UTF8", "-@"]).arg(&argfile).status().unwrap();
    assert!(st.success());
    let map = ffmpegpictureui_rs::metadata::read_metadata(&s, &meta_file).expect("read metadata");
    assert_eq!(map.get("标题").map(String::as_str), Some("旧标题"), "map: {map:?}");
    assert_eq!(map.get("艺术家").map(String::as_str), Some("测试作者"));
    assert_eq!(map.get("相机制造商").map(String::as_str), Some("TestCam"));
    assert_eq!(map.get("拍摄日期").map(String::as_str), Some("2024:01:02 03:04:05"));
    let mut new_values = map.clone();
    new_values.insert("标题".into(), "新标题".into());
    new_values.remove("艺术家");
    new_values.insert("相机型号".into(), "NewModel".into());
    ffmpegpictureui_rs::metadata::write_metadata(&s, &meta_file, &new_values, &map).expect("write metadata");
    let map2 = ffmpegpictureui_rs::metadata::read_metadata(&s, &meta_file).expect("read metadata 2");
    assert_eq!(map2.get("标题").map(String::as_str), Some("新标题"), "map2: {map2:?}");
    assert!(!map2.contains_key("艺术家"), "artist should be cleared: {map2:?}");
    assert_eq!(map2.get("相机型号").map(String::as_str), Some("NewModel"));
    // Thumbnail embedding + strip on conversion path.
    let out2 = dir.join("with-thumb.jpg");
    let _ = fs::remove_file(&out2);
    let mut ot = Options::default();
    ot.set_format("jpg");
    ot.thumbnail = true;
    ot.thumbnail_size = 96;
    ot.thumbnail_quality = 70;
    let (res, logs) = run(&s, &src, &out2, &ot);
    assert!(res.is_ok(), "thumbnail conversion failed: {logs}");
    let out = Command::new(&exif).args(["-s", "-ThumbnailImage"]).arg(&out2).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Binary data"), "thumbnail not embedded: {text} / {} bytes", out.stdout.len());
    // Privacy strip of seeded metadata on conversion.
    let out3 = dir.join("stripped.jpg");
    let _ = fs::remove_file(&out3);
    let mut os = Options::default();
    os.set_format("jpg");
    os.strip_all_exif = true;
    os.strip_xmp = true;
    os.strip_gps = true;
    let (res, logs) = run(&s, &meta_file, &out3, &os);
    assert!(res.is_ok(), "strip conversion failed: {logs}");
    let map3 = ffmpegpictureui_rs::metadata::read_metadata(&s, &out3).expect("read stripped");
    assert!(!map3.contains_key("相机制造商"), "Make survived strip: {map3:?}");
    assert!(!map3.contains_key("GPS 纬度"), "GPS survived strip: {map3:?}");
}

#[test]
fn single_image_gainmap_from_declared_hdr_source() {
    let s = Settings::default();
    if s.tool("ffmpeg").is_none() { return; }
    let dir = work_dir();
    let hdr = dir.join("hdr-src.tiff");
    if !hdr.exists() {
        let st = Command::new(ffmpeg())
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=160x120:rate=1", "-frames:v", "1", "-pix_fmt", "rgb48le"])
            .arg(&hdr).status().unwrap();
        assert!(st.success());
    }
    let output = dir.join("single-gainmap.jpg");
    let _ = fs::remove_file(&output);
    let mut o = Options::default();
    o.set_format("jpg");
    o.use_advanced_color = true;
    o.color_space = "BT.2020 PQ".into();
    o.color_primaries = "bt2020".into();
    o.color_trc = "smpte2084".into();
    o.color_matrix = "bt2020nc".into();
    o.quality = 82;
    o.gainmap_enable = true;
    o.gainmap_type = "rgb".into();
    o.gainmap_metadata = "both".into();
    o.gainmap_downsample = 2;
    o.gainmap_nits = 1000;
    let (res, logs) = run(&s, &hdr, &output, &o);
    assert!(res.is_ok(), "single gainmap failed: {:?}\n{logs}", res.err());
    let data = fs::read(&output).unwrap();
    assert!(data.windows(4).any(|w| w == b"MPF\0"));
    assert!(data.windows(28).any(|w| w == b"urn:iso:std:iso:ts:21496:-1\0"));
    assert!(image::load_from_memory(&data).is_ok());
}

fn probe_width_height(path: &Path) -> (u32, u32) {
    let probe = Settings::default().ffprobe();
    let out = Command::new(probe).args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0"]).arg(path).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let mut it = text.trim().split(',');
    (it.next().unwrap_or("0").parse().unwrap_or(0), it.next().unwrap_or("0").parse().unwrap_or(0))
}

#[test]
fn max_dimension_animation_scale_and_overwrite_guard() {
    let s = Settings::default();
    if s.tool("ffmpeg").is_none() { return; }
    let dir = work_dir();
    let img = make_png(&dir);
    // max dimension 160 → 160x120 (even dimensions, aspect preserved)
    let out = dir.join("maxdim.jpg");
    let _ = fs::remove_file(&out);
    let mut o = Options::default();
    o.set_format("jpg");
    o.enable_max_dimension = true;
    o.max_dimension = 160;
    let (res, logs) = run(&s, &img, &out, &o);
    assert!(res.is_ok(), "{logs}");
    assert_eq!(probe_width_height(&out), (160, 120));
    // overwrite guard
    o.allow_overwrite = false;
    let (res, _) = run(&s, &img, &out, &o);
    assert!(res.is_err() && res.unwrap_err().contains("已存在"));
    // animation scale width + duration on GIF
    let clip = make_clip(&dir);
    let out_gif = dir.join("scaled.gif");
    let _ = fs::remove_file(&out_gif);
    let mut og = Options::default();
    og.set_format("gif");
    og.mode = "animation".into();
    og.anim_fps = Some(5);
    og.anim_scale_w = 160;
    og.anim_duration = Some(0.4);
    og.anim_loop = 0;
    let (res, logs) = run(&s, &clip, &out_gif, &og);
    assert!(res.is_ok(), "{logs}");
    assert_eq!(probe_width_height(&out_gif), (160, 90));
    // Entropy-only requires jpegtran, and reports a clear error when absent.
    if s.tool("jpegtran").is_none() {
        let out_e = dir.join("entropy-only.jpg");
        let mut oe = Options::default();
        oe.set_format("jpg");
        oe.jpeg_encoder = "EntropyOnly".into();
        let (res, _) = run(&s, &out, &out_e, &oe);
        assert!(res.is_err() && res.unwrap_err().contains("jpegtran"));
    }
}

#[test]
fn jxr_fallback_or_external_encoder_produces_file() {
    let s = Settings::default();
    if s.tool("ffmpeg").is_none() { return; }
    let dir = work_dir();
    let img = make_png(&dir);
    let out = dir.join("out.jxr");
    let _ = fs::remove_file(&out);
    let mut o = Options::default();
    o.set_format("jxr");
    let (res, logs) = run(&s, &img, &out, &o);
    assert!(res.is_ok(), "jxr failed: {:?}\n{logs}", res.err());
    assert!(fs::metadata(&out).unwrap().len() > 100);
}
