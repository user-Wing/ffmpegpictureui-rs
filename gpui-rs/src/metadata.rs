use crate::settings::Settings;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

pub const CATEGORIES: &[&str] = &[
    "基本信息", "日期时间", "相机信息", "拍摄参数", "GPS 位置", "图片属性", "IPTC 信息", "XMP 信息", "色彩配置",
];

/// (中文标签, ExifTool 标签名, 分类索引) — mirrors the 95-field editor of the
/// original application (Basic 17, DateTime 6, Camera 10, Shooting 19,
/// GPS 8, Image 10, IPTC 11, XMP 8, Color 6).
pub const FIELDS: &[(&str, &str, usize)] = &[
    ("标题", "Title", 0), ("描述", "Description", 0), ("作者", "Author", 0), ("艺术家", "Artist", 0),
    ("版权", "Copyright", 0), ("注释", "Comment", 0), ("关键词", "Keywords", 0), ("评级", "Rating", 0),
    ("文档名称", "DocumentName", 0), ("软件", "Software", 0), ("主题", "Subject", 0), ("说明", "Instructions", 0),
    ("类别", "Category", 0), ("子类别", "SupplementalCategories", 0), ("来源", "Source", 0), ("署名", "Credit", 0),
    ("原始文件名", "OriginalFileName", 0),
    ("拍摄日期", "DateTimeOriginal", 1), ("创建日期", "CreateDate", 1), ("修改日期", "ModifyDate", 1),
    ("数字化日期", "DigitizationDate", 1), ("获取日期", "DateAcquired", 1), ("GPS 日期", "GPSDateTime", 1),
    ("相机制造商", "Make", 2), ("相机型号", "Model", 2), ("相机序列号", "BodySerialNumber", 2),
    ("相机所有者", "CameraOwnerName", 2), ("镜头制造商", "LensMake", 2), ("镜头型号", "LensModel", 2),
    ("镜头序列号", "LensSerialNumber", 2), ("镜头规格", "LensSpecification", 2), ("镜头ID", "LensID", 2),
    ("镜头信息", "LensInfo", 2),
    ("焦距", "FocalLength", 3), ("35mm 等效焦距", "FocalLengthIn35mmFormat", 3), ("光圈", "FNumber", 3),
    ("最大光圈", "MaxApertureValue", 3), ("ISO", "ISO", 3), ("曝光时间", "ExposureTime", 3),
    ("快门速度", "ShutterSpeedValue", 3), ("曝光补偿", "ExposureBiasValue", 3), ("曝光程序", "ExposureProgram", 3),
    ("曝光模式", "ExposureMode", 3), ("测光模式", "MeteringMode", 3), ("场景类型", "SceneCaptureType", 3),
    ("感光方式", "SensingMethod", 3), ("闪光灯", "Flash", 3), ("白平衡", "WhiteBalance", 3),
    ("光源", "LightSource", 3), ("对比度", "Contrast", 3), ("饱和度", "Saturation", 3), ("锐度", "Sharpness", 3),
    ("GPS 纬度", "GPSLatitude", 4), ("GPS 经度", "GPSLongitude", 4), ("GPS 海拔", "GPSAltitude", 4),
    ("GPS 纬度参考", "GPSLatitudeRef", 4), ("GPS 经度参考", "GPSLongitudeRef", 4),
    ("GPS 海拔参考", "GPSAltitudeRef", 4), ("GPS 地图基准", "GPSMapDatum", 4), ("GPS 处理方法", "GPSProcessingMethod", 4),
    ("方向", "Orientation", 5), ("图像描述", "ImageDescription", 5), ("用户注释", "UserComment", 5),
    ("图像宽度", "ImageWidth", 5), ("图像高度", "ImageHeight", 5), ("位深", "BitsPerSample", 5),
    ("压缩", "Compression", 5), ("分辨率单位", "ResolutionUnit", 5), ("X 分辨率", "XResolution", 5),
    ("Y 分辨率", "YResolution", 5),
    ("IPTC 署名", "Byline", 6), ("IPTC 署名头衔", "BylineTitle", 6), ("IPTC 标题", "Headline", 6),
    ("IPTC 说明", "Caption", 6), ("IPTC 说明作者", "CaptionWriter", 6), ("IPTC 特殊说明", "SpecialInstructions", 6),
    ("IPTC 国家", "Country", 6), ("IPTC 省/州", "ProvinceState", 6), ("IPTC 城市", "City", 6),
    ("IPTC 地点", "Location", 6), ("IPTC 版权声明", "CopyrightNotice", 6),
    ("XMP 创建者", "Creator", 7), ("XMP 创建工具", "CreatorTool", 7), ("XMP 权利", "Rights", 7),
    ("XMP 网页声明", "WebStatement", 7), ("XMP 标记", "Label", 7), ("XMP 评级", "Rating", 7),
    ("XMP 标识符", "Identifier", 7), ("XMP 使用条款", "UsageTerms", 7),
    ("色彩空间", "ColorSpace", 8), ("Gamma", "Gamma", 8), ("白点", "WhitePoint", 8),
    ("原色", "PrimaryChromaticities", 8), ("ICC 配置文件", "ICCProfile", 8), ("色彩模式", "ColorMode", 8),
];

pub fn exiftool(settings: &Settings) -> Option<std::path::PathBuf> { settings.tool("exiftool") }

fn run_exiftool(settings: &Settings, args: &[String]) -> Result<String, String> {
    let tool = exiftool(settings).ok_or_else(|| "未找到 exiftool。请在「设置 → 外部工具」中指定 exiftool 路径后重试".to_string())?;
    // ExifTool's Windows launcher mangles non-ASCII command-line arguments.
    // Passing arguments through a UTF-8 argfile keeps Chinese metadata and
    // Unicode paths intact.
    let dir = settings.cache_root();
    let _ = std::fs::create_dir_all(&dir);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let argfile = dir.join(format!("exiftool-{}-{stamp}.args", std::process::id()));
    let mut text = String::new();
    for a in args {
        // Argfile format: one argument per line; reject embedded CR/LF defensively.
        text.push_str(&a.replace(['\r', '\n'], " "));
        text.push('\n');
    }
    let _ = std::fs::write(&argfile, text);
    let mut cmd = Command::new(&tool);
    cmd.args(["-charset", "filename=UTF8", "-@"]).arg(&argfile).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = cmd.output().map_err(|e| format!("无法启动 exiftool：{e}"))?;
    let _ = std::fs::remove_file(&argfile);
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(if stdout.is_empty() { stderr } else { stdout })
    } else {
        Err(format!("exiftool 执行失败（退出码 {:?}）：{}", out.status.code(), if stderr.is_empty() { stdout } else { stderr }))
    }
}

fn json_to_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Array(a) => a.iter().map(json_to_string).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "),
        Value::Object(o) => o.iter().map(|(k, v)| format!("{k}: {}", json_to_string(v))).collect::<Vec<_>>().join("; "),
    }
}

pub fn read_metadata(settings: &Settings, file: &Path) -> Result<HashMap<String, String>, String> {
    let out = run_exiftool(settings, &[
        "-j".into(), "-G1".into(), "-s".into(), "-charset".into(), "exif=UTF8".into(),
        file.to_string_lossy().to_string(),
    ])?;
    let v: Value = serde_json::from_str(&out).map_err(|e| format!("无法解析 exiftool 输出：{e}"))?;
    let obj = v.get(0).and_then(|x| x.as_object()).ok_or_else(|| "exiftool 未返回元数据对象".to_string())?;
    // Collect flattened group/tag → value, preferring EXIF, XMP, IPTC, then any group.
    let mut buckets: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for (k, val) in obj {
        let (group, tag) = k.rsplit_once(':').unwrap_or(("", k.as_str()));
        let s = json_to_string(val);
        if s.is_empty() { continue; }
        buckets.entry(tag.to_lowercase()).or_default().push((group.to_lowercase(), s));
    }
    let mut result = HashMap::new();
    for (label, tag, _) in FIELDS {
        if let Some(list) = buckets.get(&tag.to_lowercase()) {
            let pick = |g: &str| list.iter().find(|(group, _)| group == g).map(|(_, v)| v.clone());
            let value = pick("exif").or_else(|| pick("xmp")).or_else(|| pick("iptc")).or_else(|| pick("gps"))
                .or_else(|| pick("exififd")).or_else(|| pick("composite")).or_else(|| list.first().map(|(_, v)| v.clone()));
            if let Some(v) = value { result.insert((*label).to_string(), v); }
        }
    }
    Ok(result)
}

/// Computed / structural tags are read-only in practice; skip them on write.
const READONLY_TAGS: &[&str] = &["ImageWidth", "ImageHeight", "BitsPerSample", "Compression", "ColorMode", "ICCProfile", "Gamma", "ColorSpace"];

pub fn write_metadata(settings: &Settings, file: &Path, values: &HashMap<String, String>, original: &HashMap<String, String>) -> Result<String, String> {
    let mut args: Vec<String> = vec!["-overwrite_original".into(), "-charset".into(), "exif=UTF8".into()];
    for (label, tag, _) in FIELDS {
        if READONLY_TAGS.iter().any(|t| t.eq_ignore_ascii_case(tag)) { continue; }
        let current = values.get(*label).map(String::as_str).unwrap_or("");
        if !current.is_empty() && !current.contains('\n') && !current.contains('\r') {
            args.push(format!("-{tag}={current}"));
        } else if original.get(*label).is_some_and(|o| !o.is_empty()) {
            args.push(format!("-{tag}="));
        }
    }
    if args.len() <= 4 { return Ok("没有可写入的字段".into()); }
    args.push(file.to_string_lossy().to_string());
    run_exiftool(settings, &args)
}

pub fn embed_icc(settings: &Settings, file: &Path, icc: &Path) -> Result<String, String> {
    run_exiftool(settings, &[
        "-overwrite_original".into(),
        format!("-icc_profile<={}", icc.display()),
        file.to_string_lossy().to_string(),
    ])
}

pub fn clear_all(settings: &Settings, file: &Path) -> Result<String, String> {
    run_exiftool(settings, &["-overwrite_original".into(), "-all=".into(), file.to_string_lossy().to_string()])
}

pub fn version(settings: &Settings) -> Option<String> {
    let tool = exiftool(settings)?;
    let mut cmd = Command::new(tool);
    cmd.arg("-ver").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = cmd.output().ok()?;
    if out.status.success() { Some(String::from_utf8_lossy(&out.stdout).trim().to_string()) } else { None }
}
