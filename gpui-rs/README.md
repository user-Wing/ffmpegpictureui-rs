# FFmpegPictureUI · GPUI Edition

FFmpegPictureUI 的 Rust + GPUI 界面重构版。界面按 `3fui-rs` 的设计逻辑重新规划为「工作台 / 转换参数 / 预设库 / 元数据 / GainMap 合成 / 设置」六个页面。

**所有转换、色彩管理、ICC、PNG cICP、容器 ICC-CICP 双写、GainMap 与编码流程都直接运行原版 C# 纯托管引擎**（`QueueProcessor` / `GainMapComposeService` 及 `Services/ColorMapping` 全量代码）。GPUI 只负责界面、队列调度、参数收集和日志呈现；不再用 FFmpeg zscale/tonemap 近似原版色彩引擎。

## 架构

```
ffmpegpictureui-rs.exe (Rust + GPUI 0.3，自绘界面)
        │  JSONL 协议（stdin/stdout 之外：--spec <json> → stdout 事件）
        ▼
engine/PictureUiEngineHost.exe (.NET 11，引用原版 FfmpegGui.csproj)
        ├── 原版 QueueProcessor / FfmpegCommandBuilder / ColorMapping(逐像素 H1 内核、ICC 生成器、色彩策略与审计)
        ├── 原版 PngCicpService / IccProfileService / ImageEncoderArgs / Cjxl / Cjpegli / Jxr / Dng / RawService
        ├── 原版 GainMapEncoder / GainMapDecoder / GainMapComposeService / JpegEntropyService
        └── engine/PLAN：原版发布包完整工具链（FFmpeg-full、libjxl、artifacts、ExifTool、jpegtran）
```

- 每次转换任务由 GPUI 以单个任务规格启动一个宿主进程，宿主调用原版 `QueueProcessor` 并以 100% 原版路径执行；进度、日志、命令和终态通过 JSONL 实时回传。
- GainMap 合成页面调用原版 `GainMapComposeService`（支持 JPEG APP2/XMP/MPF、AVIF `tmap`、JXL `jhgm`、单图 HDR→GainMap）。
- 原版 `MainWindow.BuildQueueItemCommand` 被反射调用生成准确的命令预览（失败时由 Rust 侧给出近似预览）。
- Rust 自带的轻量转换实现只作为宿主缺失时的回退，并由 `PICTUREUI_RUST_ENGINE=1` 强制启用；生产路径不经过它。

原项目（C# / Avalonia，v1.6.0-rc5）位于上一级目录，未改其源码逻辑；`engine-host` 只是新增的 headless 入口项目。

## 界面预览

工作台（真实转换完成后的界面）：

![工作台](docs/screenshots/workbench.png)

| 参数 · 输出与质量 | 参数 · 色彩管理 |
|---|---|
| ![输出与质量](docs/screenshots/params-output.png) | ![色彩管理](docs/screenshots/params-color.png) |

| 预设库 | 元数据编辑 |
|---|---|
| ![预设库](docs/screenshots/presets.png) | ![元数据](docs/screenshots/metadata.png) |

| GainMap 合成（原版引擎） | 设置 |
|---|---|
| ![GainMap](docs/screenshots/gainmap.png) | ![设置](docs/screenshots/settings.png) |

浅色主题：

![浅色主题](docs/screenshots/workbench-light.png)

## 功能

### 转换引擎（原版 C# 全量）
- **格式**：JPEG、PNG、WebP、AVIF、JPEG XL、TIFF、JPEG XR、GIF、APNG、WebM Telegram Sticker、BMP、DNG；HEIC/RAW 作为输入。
- **编码器**：FFmpeg 全部编码后端、libaom-av1、libsvtav1、av1_nvenc、av1_qsv、av1_amf、av1_vaapi、cjpegli（JPEG LI）、cjxl（JPEG XL）、JxrEncApp、dngtool（RAW / DNG）、jpegtran（JPEG 仅熵编码）、oxipng（PNG 后处理）、avifenc。
- **色彩引擎**：原版纯托管逐像素 H1 内核、ColorStrategy（推荐 / 携带 / 仅 CICP / 手动）、ColorIntentFactory、ColorTransformPlan、ColorEngineRouter、RawColorPipeline、TransferCurve、ToneMapping、BT.2100 OOTF、BT.2446-A、Gamut Map 等全部执行。
- **ICC 与 CICP**：原版 ICC 生成器（IccProfileService / IccProfileBuilder，v4.4 与 v2 兼容档）、PNG `cICP` 写入、PNG iCCP、JPEG APP2 ICC 嵌入与回读校验、WebP ICCP、TIFF/BigTIFF ICC、AVIF `colr` ICC+CICP、JXL ICC/CICP、JPEG XR ICC 元数据；色彩策略与写入后的读回审计均走原版代码。
- **GainMap**：原版 GainMapEncoder / GainMapDecoder / GainMapComposeService：JPEG Ultra HDR（ISO 21496-1 + XMP hdrgm + MPF）、AVIF `tmap`、JXL `jhgm`、单图 HDR→GainMap、两图合成（SDR 底图 + HDR 参考）；回读自检由原版完成。
- **高级功能**：PNG 预测/DPI/oxipng、JPEG Huffman/DCT/渐进/cjpegli 全套、JPEG 仅熵编码（基础/激进的容器结构清理）、WebP 预设/无损压缩、AVIF libaom/SVT/NVENC/QSV/AMF/VAAPI 私有选项、JXL effort/modular/渐进/光子噪声/JPEG 无损重封装、TIFF 压缩/DPI、GIF 调色板/抖动、动图帧率/循环/缩放/时长、WebM Sticker 256 KB 约束、DNG 全套参数、RAW 管线（dngtool + LibRaw/Adobe DNG SDK）。
- **元数据**：原版 ExifTool 服务（读取/保留/剥离/缩略图/ICC 附着）与全部隐私清理选项。

### GPUI 界面
- 自绘标题栏、左侧分组导航、卡片式参数区、深色 / 浅色统一调色板。
- 工作台：输出设置 + 队列 + 详情（详情 / 命令 / 日志），每任务独立日志、进度、耗时、命令预览、SSIM/PSNR 分析、打开输出位置。
- 批量队列：并发 1–128；暂停派发、停止、重跑、移除、清空、清除已完成；待处理任务实时跟随当前参数并快照至运行任务。
- 参数页 8 组标签；覆盖原版全部 GUI 参数（含原版隐藏项由原版能力决定）。
- 预设库：原版 29 个内置预设 + 用户预设（PascalCase JSON 兼容原版），搜索、来源筛选、详情、应用、保存、导入、导出、删除。
- 元数据编辑：95 字段 / 9 分类，读取 / 应用 / 撤销 / 清空 / 嵌入 ICC，UTF-8 参数文件支持中文元数据。
- GainMap 合成页：SDR/HDR 槽、配对队列、日志、JPEG/AVIF/JXL 与 ISO/XMP/两者。
- 系统托盘（Windows）：显示主窗口、暂停/继续队列、退出；关闭到托盘。
- 设置：目录、13 项工具检测与自定义路径、并发、优先级、保持唤醒、主题、语言、格式筛选、缓存目录。

## 工具链（已放入 `engine/PLAN`，随包分发）

| 工具 | 来源 | 状态 |
|---|---|---|
| `ffmpeg.exe` / `ffprobe.exe` / `ffplay.exe` | 原版发布包 `PLAN/ffmpeg-full`（git-2026-10-11） | 已打包并实测 |
| `cjxl.exe` / `djxl.exe` / `cjpegli.exe` / `jxlinfo.exe` | 原版发布包 `PLAN/jxl/bin`（v0.12.0） | 已打包并实测 |
| `JxrEncApp.exe` / `JxrDecApp.exe` | 原版发布包 `PLAN/artifacts` | 已打包并实测 |
| `dngtool.exe` | 原版发布包 `PLAN/artifacts` | 已打包并探测 |
| `avifenc.exe` + `avif.dll` | 原版发布包 `PLAN/artifacts` | 已打包并探测 |
| `oxipng.exe` | 原版发布包 `PLAN/artifacts` | 已打包并实测 |
| `jpegtran.exe` + `turbojpeg.dll` / `jpeg62.dll` | libjpeg-turbo 3.2.2（拉取到 `deps-full\libjpeg-turbo` 后复制） | 已打包并实测 |
| `exiftool.exe` + `exiftool_files/` | 原版发布包 `PLAN/exiftool` | 已打包并实测 |

原始下载来源：
- 原版完整包：`https://github.com/luoye-cpu/ffmpegPictureUI/releases/download/1.6.0RC4/FFmpegPictureUI-v1.6.0-rc4-x64-full.7z`（解压到 `C:\Private\ffmpeg-native\deps-full\pictureui-tools`）
- libjpeg-turbo：`https://github.com/libjpeg-turbo/libjpeg-turbo/releases/download/3.2.2/libjpeg-turbo-3.2.2-vc-x64.exe`（`deps-full\libjpeg-turbo\bin\jpegtran.exe`）
- `deps-full` 原有的 `bin/bin` FFmpeg 与源码保留不动；`deps-full` 中没有 `avifdec.exe`，引擎不依赖它。

## 构建

要求：Windows x64、Rust 1.85+（edition 2024）、Visual Studio C++ Build Tools、.NET 11 SDK（重建宿主机时需要）。

```powershell
# 1) 宿主（引用原版 FfmpegGui.csproj；engine-host/global.json 允许当前预览 SDK）
cd engine-host
dotnet publish -c Release -r win-x64 -o publish
Copy-Item publish\* ..\engine\ -Recurse -Force

# 2) GPUI 界面
cd ..
cargo test                      # 18 passed（12 Rust + 6 native）
cargo build --release
.\publish.ps1                   # 生成 dist/ffmpegpictureui（含 engine）与 zip
# 或一步：.\publish.ps1 -BuildEngineHost
```

引擎工具已在 `engine/PLAN`，构建无需联网下载工具；更换工具版本只需替换对应文件。

运行：`.\dist\ffmpegpictureui\ffmpegpictureui-rs.exe`。

## 验证

`cargo test`：
- `tests/backend.rs`（12 项）：Rust 回退引擎的格式矩阵、动画、WebM 约束、质量分析、命名规则、预设 JSON、ExifTool 元数据/缩略图/剥离、Ultra HDR 结构、单图 GainMap、最长边/覆盖保护、JXR。
- `tests/native_engine.rs`（6 项，全部走原版引擎宿主）：
  1. `native_host_selfcheck_finds_every_bundled_tool`：PLAN 中 FFmpeg、cjxl、djxl、cjpegli、Jxr、ExifTool、dngtool、avifenc 全部就绪。
  2. `native_color_engine_icc_and_preview_are_used`：原版逐像素色彩引擎（Display P3 目标）→ 生成标准 ICC → JPEG 含 `ICC_PROFILE` 段；原版命令预览可用。
  3. `native_cjxl_cjpegli_entropy_and_formats`：cjpegli、cjxl（JPEG 无损重封装）、jpegtran 仅熵编码、JxrEncApp、PNG（oxipng）、WebP、AVIF、JXL、TIFF、GIF、BMP。
  4. `native_colour_engine_writes_png_cicp_icc_and_container_delivery`：16-bit PNG BT.2020 PQ 输出含 `cICP` 块（原版 PngCicpService）+ pngopt；WebP 含 `ICCP`；AVIF Display P3 按原版策略 CICP-only（日志含“CICP 优先”），携带源 ICC 时 AVIF 同时写入 `colr` CICP 与 ICC；ICC+CICP 双写审计由原版完成。
  5. `native_gainmap_compose_jpeg_and_avif`：原版 GainMapComposeService 输出 JPEG（cjpegli / mjpeg）、AVIF（libaom-av1）、JXL（cjxl），均通过原版回读自检。
  6. `native_single_image_gainmap_uses_original_gainmap_engine`：HDR 源（PNG cICP PQ）→ 原版 GainMap 管线输出 JPEG Ultra HDR（MPF 容器）并通过自检。
- 界面截图：`cargo build --features visual-check` 后，由 GPUI `Window::render_to_image()` 对全部页面实际渲染；另含工作台入队→开始→完成的端到端自测、GainMap 页面配对→开始→完成的自测与元数据页实测（ExifTool 可用）。

## 已知边界

转换与色彩引擎已完整走原版 C# 代码，不再存在“用 FFmpeg 近似色彩引擎”的缺口。仍未移植的是界面/外围层：

- 原版 headless CLI、IPC 服务、简洁模式覆盖层、Avalonia 渲染后端选择菜单未接入（GPUI 自行管理渲染）。
- 英文界面覆盖导航、标题、主要按钮与设置项；高级参数说明和下拉项大部分仍为中文。
- 元数据编辑使用 GPUI 侧的 ExifTool 桥（95 字段、UTF-8 argfile、与后端测试一致），不是原版 `ExifToolService` 的 UI 路径；输出内容语义相同。
- 质量分析按钮仍由 Rust 侧 FFmpeg `ssim`/`psnr` 计算（结果与指标一致），未调用原版自研 AVX512 PSNR/SSIM 实现；如需逐位一致可后续接入宿主。
- 未在本机实测：需要 GPU 的 AV1 硬件编码器、需要 RAW 样本的 dngtool 输入路径、HEIC/RAW 输入、`avifdec`（未随包提供）。这些路径全部由原版引擎处理，工具缺失时按原版错误语义报错。
- 预设管理没有原版的“同名覆盖确认弹窗”；同名保存直接覆盖，导入重名自动追加序号。
- 系统托盘与关闭到托盘已实现并编译，自动化会话未做托盘点击实测。

## 许可

GPL-3.0-only（与原项目一致）。原项目图标、界面语义、C# 引擎、预设名称与工具包来自 [luoye-cpu/ffmpegPictureUI](https://github.com/luoye-cpu/ffmpegPictureUI)；原版 LICENSE / NOTICE / THIRD-PARTY-NOTICES 在上一级目录并随包附带。libjpeg-turbo 等第三方工具遵循各自许可（见原版 THIRD-PARTY-NOTICES 与工具包内许可文件）。
