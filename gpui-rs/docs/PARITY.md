# 功能对照与验证边界

对照基准：`../src/FfmpegGui`（v1.6.0-rc5，Avalonia UI，约 7.2 万行 C#）。

**架构结论**：转换、色彩、ICC、PNG cICP、容器 ICC-CICP 双写、GainMap、熵编码与外部编码器全部由原版 C# 纯托管引擎执行（`engine/PictureUiEngineHost.exe` 引用原版 `FfmpegGui.csproj`，调用 `QueueProcessor` / `GainMapComposeService`）。GPUI 仅负责界面、队列与参数采集。因此本表不再标记“色彩引擎未接入”一类缺口。

状态说明：
- **原版引擎·实测**：由原版 C# 代码执行，`tests/native_engine.rs` 或界面端到端自测覆盖。
- **原版引擎·未实测**：由原版 C# 代码执行，但本机缺少硬件/样本，未单独跑过。
- **GPUI 侧实现**：由 Rust 层实现（界面、队列、文件管理、元数据编辑器等）。
- **未接入**：界面/外围层尚未移植。

## 转换格式与功能

| 功能 | 状态 | 验证 / 说明 |
|---|---|---|
| JPEG（FFmpeg mjpeg、q:v、Huffman、DCT） | 原版引擎·实测 | `native_color_engine_icc_and_preview_are_used`、`native_gainmap_compose_*`（mjpeg 底图） |
| JPEG LI（cjpegli，distance、色度、渐进、Huffman/自适应量化） | 原版引擎·实测 | `native_cjxl_cjpegli_entropy_and_formats`（cjpegli 输出）；全部参数经 `PresetData` 传入原版 `FfmpegOptions` |
| PNG（compression_level、pred、dpi、16-bit、oxipng 档位） | 原版引擎·实测 | `native_colour_engine_writes_png_cicp_icc_and_container_delivery`（16-bit + pngopt max） |
| WebP 有损 / 无损 | 原版引擎·实测 | 格式矩阵与 WebP ICCP 测试 |
| AVIF（libaom-av1 / libsvtav1 / 硬件后端选项） | 原版引擎·实测（libaom）；libsvtav1 / 硬件后端未单独实测 | `native_smoke` 与色彩交付测试；NVENC/QSV/AMF/VAAPI 依赖对应 GPU |
| JPEG XL（libjxl 与 cjxl，effort/distance/modular/渐进/光子噪声/JPEG 无损重封装） | 原版引擎·实测（libjxl、cjxl repack）；渐进/光子噪声未单独实测 | `native_cjxl_cjpegli_entropy_and_formats` |
| TIFF（raw/lzw/deflate/packbits、dpi、位深） | 原版引擎·实测 | 格式矩阵测试 |
| GIF / APNG 动画 | 原版引擎·实测（GIF、APNG 经 Rust 回退测试；原生引擎走同一选项映射） | 原版调色板/抖动/循环/帧率/缩放/时长 |
| WebM Telegram Sticker（VP9+alpha、≤512、≤3s、≤30fps、≤256KB） | 原版引擎（本机未单独用原生宿主验证） | Rust 回退测试覆盖同一约束；原生宿主使用原版 QueueProcessor |
| JPEG XR（JxrEncApp，缺省回退 libjxr） | 原版引擎·实测（JxrEncApp） | `native_cjxl_cjpegli_entropy_and_formats` |
| DNG 输出 / RAW 输入 / LibRaw / Adobe DNG SDK | 原版引擎·未实测 | dngtool 已探测可用；本机没有 RAW 样本；`raw_color_target` 等选项原样传入 |
| BMP | 原版引擎·实测 | 格式矩阵测试 |
| JPEG 仅熵编码（jpegtran Basic / Aggressive） | 原版引擎·实测（Basic）；激进档原版逻辑未单独实测 | `native_cjxl_cjpegli_entropy_and_formats` 实测 Basic |
| JPEG 替换源文件 | 原版引擎（替换流程由原版 SourceFileReplacement 执行；GPUI 提供风险确认与解析） | 未做破坏性实测；选项与布尔经原版 `QueueProcessor` |
| JPEG Entropy GainMap 重写（`jpeg-entropy-gainmap`） | 原版引擎·未实测 | 选项已传入 |
| 最长边限制 / 输出命名 / 保留目录结构 / `.png` 兼容后缀 / 覆盖保护 | GPUI 侧实现（原生输出路径由 GPUI 计算；原版 `AppendPngExtension` 由宿主执行） | Rust 回退测试 + 原生端到端 |
| 质量分析 SSIM/PSNR | GPUI 侧实现（FFmpeg ssim/psnr） | 结果语义一致；未调用原版自研 AVX512 实现（见已知边界） |
| 工作台 / 队列 / 并发 / 暂停 / 停止 / 参数同步 | GPUI 侧实现 | 界面端到端自测；并发以多宿主进程实现 |
| 进程优先级 / 保持系统唤醒 | GPUI 侧实现（原版 `FfmpegPriority` 也传给宿主） | 未做行为级实测 |

## 色彩管理（全部原版引擎）

| 功能 | 状态 | 验证 / 说明 |
|---|---|---|
| 逐像素 H1 内核（ColorKernels、TransferCurve、BT.2100 OOTF、BT.2446-A、Gamut Map） | 原版引擎·实测 | 原生测试日志出现 `[色彩引擎] … 后端=H1(进程内融合内核)`，像素确实经内核变换 |
| ColorIntentFactory / ColorStrategyPlanning / ColorTransformPlan / ColorEngineRouter / RawColorPipeline | 原版引擎·实测（常规路径） | 同上；RAW 路径见 DNG/RAW 行 |
| 色彩策略 推荐 / 携带 / 仅 CICP / 手动 | 原版引擎·实测（推荐、携带）；仅 CICP / 手动经同一原版代码 | `native_colour_engine_writes_png_cicp_icc_and_container_delivery`（推荐 → CICP-only；携带 → ICC+CICP） |
| 自动 ICC 生成器（IccProfileService / IccProfileBuilder v4.4 / v2） | 原版引擎·实测 | JPEG 输出检出 `ICC_PROFILE`；原版日志 `[icc] Generated ICC v4.4 delivered; output profile bytes independently verified.` |
| PNG cICP 块写入（PngCicpService） | 原版引擎·实测 | 16-bit BT.2020 PQ PNG 检出 `cICP` 块；日志 `[png3] 已写入 cICP（primaries=9, transfer=16 …）` |
| PNG iCCP / JPEG APP2 ICC / WebP ICCP / TIFF/BigTIFF ICC | 原版引擎·实测（JPEG、WebP、PNG）；TIFF/JXR 未单独实测 | JPEG 含 ICC_PROFILE、WebP 含 ICCP |
| AVIF `colr` ICC+CICP 双写 / JXL ICC+CICP / JPEG XR 色彩元数据 | 原版引擎·实测（AVIF）；JXL/JXR 未单独实测 | AVIF Display P3 推荐策略按原版为 CICP-only；携带带 ICC 的 P3 源时 AVIF 同时含 ICC 与 CICP |
| HDR→SDR 色调映射（auto→Mobius、hable、reinhard、bt2446a）与 HDR 直通 | 原版引擎（测试中 HDR PNG→AVIF 未单独断言 tonemap）；算法代码未改 | 选项经 `ColorToneMap` / `ColorToneMapExplicit` 传入 |
| ICC 元数据读取 / 灰区判定 / 色彩冲突拒绝（exit 91） | 原版引擎·实测 | 携带策略对无 ICC 源 AVIF 的契约拒绝在测试中实际触发（退出码 91） |
| RAW 输出色域三档 | 原版引擎·未实测 | 选项传入 |
| 自定义 ICC 文件路径 | 原版引擎接口保留；GPUI 未提供文件选择器 | 可经预设 JSON `IccFilePath` 传入 |

## GainMap / Ultra HDR（全部原版引擎）

| 功能 | 状态 | 验证 / 说明 |
|---|---|---|
| 两图合成 JPEG Ultra HDR（cjpegli / mjpeg） | 原版引擎·实测 | `native_gainmap_compose_jpeg_and_avif`；原版回读自检通过 |
| 两图合成 AVIF `tmap`（libaom-av1） | 原版引擎·实测 | 同上，含原版 ISO-BMFF 回读 |
| 两图合成 JXL `jhgm`（cjxl） | 原版引擎·实测 | 同上，含原版 `JxlGainMapProbe` 自检 |
| 单图 GainMap（HDR 源 → JPEG） | 原版引擎·实测 | `native_single_image_gainmap_uses_original_gainmap_engine`，输出含 MPF 并通过原版处理 |
| 单图 GainMap AVIF / JXL | 原版引擎（未单独实测） | 同一原版管线，GPUI 仅传 `JpegGainMap` 与目标格式 |
| ISO 21496-1 / XMP hdrgm / 两者、峰值为 auto 或手动、RGB 三通道、下采样、底图色域 | 原版引擎 | 选项映射至原版 `GainMapCompose*` / `JpegGainMap*` 字段 |
| 增益图质量可跟随主图 | 原版引擎 | `JpegGainMapQuality = -1` 跟随主图 |

## 元数据

| 功能 | 状态 | 说明 |
|---|---|---|
| 转换时元数据保留 / 剥离 / 隐私项 / 缩略图 / ICC 后置 | 原版引擎·实测（JPEG ICC 后置、ExifTool 恢复日志） | 由原版 QueueProcessor 完成 |
| 元数据编辑器 95 字段 / 9 分类 | GPUI 侧实现 | Rust 测试覆盖 ExifTool 读取、写入中文、清空标签、隐私清理后回读、缩略图嵌入；界面截图验证加载 15/95 字段 |
| 嵌入任意 ICC | GPUI 侧实现（ExifTool） | 与转换后 ICC 自动交付分离 |

## 预设

| 功能 | 状态 | 说明 |
|---|---|---|
| 29 个内置预设 | GPUI 侧迁移（数量与应用测试通过） | 应用后所有字段经 `PresetData → ApplyPresetData` 进入原版引擎 |
| 用户预设保存 / 列表 / 应用 / 删除 | GPUI 侧实现 | `presets/*.json`，PascalCase 原版格式 |
| 导入 / 导出原版预设 JSON | GPUI 侧实现 | 兼容原版 `PresetData`；旧预设缺省字段按原版默认 |
| 同名冲突确认弹窗 / 重命名 | 未接入 | 同名直接覆盖，导入自动追加序号 |

## 桌面集成与外围

| 功能 | 状态 | 说明 |
|---|---|---|
| 深/浅主题、布局、控件 | GPUI 侧实现 | 全部页面 `render_to_image` 截图审阅；浅色主题对照度已修正 |
| 中文 / English 切换 | 部分实现 | 导航、标题、主要按钮、设置/工作台已翻译；高级参数说明与下拉项多为中文 |
| 系统托盘 / 关闭到托盘 | GPUI 侧实现·未做交互实测 | 编译通过、启动验证；托盘点击无法在自动化会话可靠测试 |
| 格式筛选（25 组） | GPUI 侧实现 | 用于文件夹扫描；配置持久化 |
| 工具检测 / 自定义路径 | GPUI 侧实现 | 现在识别 `engine/PLAN` 内全部工具（13 项工具表中除 avifdec 外均可识别） |
| headless CLI | 未接入 | 仅 GUI + 宿主内部 JSONL 接口；原版 CLI 功能未复刻到 `ffmpegpictureui-rs.exe` |
| IPC 服务 | 未接入 | — |
| 简洁模式覆盖层 | 未接入 | 工作台已按简洁流程重排 |
| 渲染后端选择（angle/vulkan/software） | 未接入 | GPUI 管理自身渲染后端 |
| 质量分析（原版 AVX512 PSNR/SSIM） | 未接入 | GPUI 用 FFmpeg ssim/psnr 代替 |
