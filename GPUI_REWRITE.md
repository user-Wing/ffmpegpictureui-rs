# GPUI 重构版入口

本仓上一级目录结构中的 `src/FfmpegGui` 是原始 C# / Avalonia 项目（v1.6.0-rc5，未改动业务代码）。

GPUI 重构版位于 **[`gpui-rs/`](gpui-rs/README.md)**：

- 运行：`gpui-rs/dist/ffmpegpictureui/ffmpegpictureui-rs.exe`（或解压 `gpui-rs/dist/ffmpegpictureui-gpui-1.7.0-win-x64.zip`）；同目录 `engine/` 必须随行
- 源码：`gpui-rs/src`（Rust 2024 · GPUI 0.3 · gpui-component 1.1）+ `gpui-rs/engine-host`（.NET 11 headless 宿主）
- 设计说明：[`gpui-rs/docs/DESIGN.md`](gpui-rs/docs/DESIGN.md)
- 功能对照与验证边界：[`gpui-rs/docs/PARITY.md`](gpui-rs/docs/PARITY.md)
- 测试：`cd gpui-rs && cargo test`（18 项：12 项 Rust 回退引擎 + 6 项原版引擎宿主；后者依赖宿主与随包工具链）
- 重建宿主：`cd gpui-rs\engine-host && dotnet publish -c Release -r win-x64 -o publish && Copy-Item publish\* ..\engine\ -Recurse -Force`
- 重新打包：`cd gpui-rs && .\publish.ps1`（`-SkipBuild` 只打包；`-BuildEngineHost` 同时重建宿主）

## 架构

- **转换、色彩管理、ICC、PNG cICP、容器 ICC-CICP 双写、GainMap、熵编码与外部编码器全部运行原版 C# 纯托管引擎**：GPUI 对每个任务启动 `engine/PictureUiEngineHost.exe --spec <json>`，宿主把参数还原为原版 `PresetData` → `FfmpegOptions.ApplyPresetData`，再调用原版 `QueueProcessor`；GainMap 页面直接调用原版 `GainMapComposeService`。原生逐像素色彩内核、自动 ICC 生成器、PNG cICP 写入与容器双写审计都来自原版 `Services/ColorMapping` 与相邻服务，不是 FFmpeg 近似实现。
- GPUI 只负责界面、队列调度、参数采集、日志与进度呈现。每次任务一个宿主进程，JSONL 回传 `log` / `status` / `done` / `preview`。
- 工具链随包放在 `gpui-rs/engine/PLAN`：原版 1.6.0-rc4 x64 full 包的 FFmpeg-full、libjxl（cjxl/djxl/cjpegli）、JxrEncApp/JxrDecApp、dngtool、avifenc、oxipng、ExifTool，外加 libjpeg-turbo 3.2.2 的 `jpegtran.exe` 及其 DLL。源包同时保留在 `C:\Private\ffmpeg-native\deps-full`。
- Rust 轻量引擎仅作宿主缺失时的回退（`PICTUREUI_RUST_ENGINE=1` 可强制启用），并承担元数据编辑器（ExifTool 桥）、预设库、文件扫描等界面侧功能。

界面参考 `../3fui-rs-extend/GPUI-3FUI` 的设计逻辑重新规划为：工作台、转换参数、预设库、元数据、GainMap 合成、设置六个页面。
