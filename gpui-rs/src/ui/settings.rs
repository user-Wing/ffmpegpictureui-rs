use super::widgets::*;
use super::*;
use crate::settings::TOOL_LABELS;
use crate::tools;

impl PictureUi {
    pub fn settings_page(&self, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let header = row().flex_shrink_0().px(px(22.)).pt(px(16.)).pb(px(12.)).gap(px(8.))
            .child(section_title(if zh { "设置" } else { "Settings" }, if zh { "目录、外部工具、并发与界面；设置保存在程序同目录，便携使用" } else { "Folders, external tools, concurrency and appearance; stored next to the executable" }, p))
            .child(div().flex_1())
            .child(self.btn("settings-save", self.t("保存设置", "Save settings"), BtnKind::Primary, true, cx, |s, _, cx| s.save_settings(cx)))
            .child(self.btn("settings-save-back", self.t("保存并返回工作台", "Save & back to workbench"), BtnKind::Secondary, true, cx, |s, _, cx| { s.save_settings(cx); s.page = Page::Workbench; cx.notify(); }));

        let dir_card = card(p).p(px(18.)).gap(px(12.))
            .child(self.panel_card(if zh { "目录与输出" } else { "Folders & output" }, ""))
            .child(col().gap(px(5.)).child(text(self.t("FFmpeg 安装目录", "FFmpeg directory"), p.sub, 11.5))
                .child(row().gap(px(6.))
                    .child(self.field_surface(&self.inputs["ffmpeg_dir"], cx))
                    .child(self.btn_s("set-ffmpeg-browse", self.t("浏览…", "Browse…"), BtnKind::Secondary, true, cx, |s, w, cx| {
                        let dialog = rfd::AsyncFileDialog::new().set_title(s.t("选择 FFmpeg 所在目录", "Choose FFmpeg folder"));
                        dialogs::folder(dialog, w, cx, |this, path, window, cx| {
                            this.settings.ffmpeg_dir = path.to_string_lossy().to_string();
                            this.set_input("ffmpeg_dir", this.settings.ffmpeg_dir.clone(), window, cx);
                            this.refresh_tools(true, cx);
                        });
                    }))
                    .child(self.btn_s("set-detect", self.t("重新检测工具", "Detect tools"), BtnKind::Secondary, true, cx, |s, _, cx| s.refresh_tools(true, cx))))
                .child(micro(self.t("留空时依次搜索：PATH、程序目录、tools / bin、常见安装目录", "When empty searches PATH, app folder, tools / bin and common install paths"), p)))
            .child(col().gap(px(5.)).child(text(self.t("默认输出目录", "Default output folder"), p.sub, 11.5))
                .child(row().gap(px(6.))
                    .child(self.field_surface(&self.inputs["output_dir"], cx))
                    .child(self.btn_s("set-output-browse", self.t("浏览…", "Browse…"), BtnKind::Secondary, true, cx, |s, w, cx| {
                        let dialog = rfd::AsyncFileDialog::new().set_title(s.t("选择默认输出目录", "Choose default output folder"));
                        dialogs::folder(dialog, w, cx, |this, path, window, cx| {
                            this.settings.output_dir = path.to_string_lossy().to_string();
                            this.set_input("output_dir", this.settings.output_dir.clone(), window, cx);
                            this.sync_pending();
                            cx.notify();
                        });
                    }))
                    .child(self.btn_s("set-output-clear", self.t("留空", "Use source"), BtnKind::Ghost, !self.settings.output_dir.is_empty(), cx, |s, w, cx| {
                        s.settings.output_dir.clear(); s.set_input("output_dir", String::new(), w, cx); s.sync_pending(); cx.notify();
                    }))))
            .child(self.toggle_row("set-preserve", self.t("保留输入目录结构", "Preserve input folder structure"), self.t("输出到指定目录时重建相对路径，包含输入根目录名", "Rebuilds relative paths under the output folder, including the root folder name"), self.settings.preserve_structure, cx, |s, _, cx| { s.settings.preserve_structure = !s.settings.preserve_structure; s.sync_pending(); cx.notify(); }))
            .child(col().gap(px(5.)).child(text(self.t("缓存 / 临时目录", "Cache / temporary folder"), p.sub, 11.5))
                .child(row().gap(px(6.))
                    .child(self.field_surface(&self.inputs["cache_dir"], cx))
                    .child(self.btn_s("set-cache-open", self.t("打开", "Open"), BtnKind::Secondary, true, cx, |s, _, _| {
                        let path = s.settings.cache_root();
                        let _ = fs::create_dir_all(&path);
                        let _ = std::process::Command::new("explorer.exe").arg(&path).spawn();
                    }))));

        // tools card
        let available = self.tools.iter().filter(|t| t.available).count();
        let mut tool_rows = col().gap(px(0.));
        let tool_map: HashMap<&str, &tools::ToolInfo> = self.tools.iter().map(|t| (t.key.as_str(), t)).collect();
        for (key, label, purpose) in TOOL_LABELS {
            let info = tool_map.get(key);
            let ok = info.is_some_and(|t| t.available);
            let version = info.map(|t| tools::short_version(t)).unwrap_or_else(|| if self.tools_checked { "未找到".into() } else { "检测中…".into() });
            let input_key = tool_input_key(key);
            let key_static: &'static str = key;
            tool_rows = tool_rows.child(
                div().flex().flex_row().items_center().gap(px(10.)).min_h(px(42.)).py(px(4.)).border_b_1().border_color(rgb(p.border))
                    .child(dot(if ok { p.success } else { if self.tools_checked { p.warn } else { p.faint } }, 7.))
                    .child(col().w(px(108.)).flex_shrink_0().gap(px(0.)).child(div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(p.text)).child(*label)).child(micro(match &info.and_then(|t| t.path.clone()) { Some(_) => version.clone(), None => if self.tools_checked { "未找到".into() } else { "…".into() } }, p)))
                    .child(div().w(px(160.)).flex_shrink_0().text_size(px(11.)).text_color(rgb(p.sub)).child(*purpose))
                    .child(div().flex_1().min_w(px(100.)).child(self.field_surface(&self.inputs[input_key], cx)))
                    .child(self.btn_s(SharedString::from(format!("tool-browse-{key_static}")), self.t("选择", "Pick"), BtnKind::Ghost, true, cx, move |s, w, cx| {
                        let dialog = rfd::AsyncFileDialog::new().set_title(format!("选择 {key_static}"));
                        dialogs::file(dialog, w, cx, move |this, path, window, cx| {
                            this.settings.tool_paths.insert(key_static.to_string(), path.to_string_lossy().to_string());
                            this.set_input(input_key, path.to_string_lossy().to_string(), window, cx);
                            this.refresh_tools(false, cx);
                        });
                    }))
                    .child(self.btn_s(SharedString::from(format!("tool-clear-{key_static}")), "×", BtnKind::Ghost, self.settings.tool_paths.get(*key).is_some_and(|v| !v.is_empty()), cx, move |s, w, cx| {
                        s.settings.tool_paths.insert(key_static.to_string(), String::new());
                        s.set_input(input_key, String::new(), w, cx);
                        s.refresh_tools(false, cx);
                    })),
            );
        }
        let tools_card = card(p).p(px(18.)).gap(px(12.))
            .child(row().child(self.panel_card(if zh { "外部工具" } else { "External tools" }, &"").child(div().flex_1())).child(
                if self.tools_checked { badge(format!("{available} / {} {}", self.tools.len(), self.t("可用", "available")), if available >= 2 { p.success } else { p.warn }, p.card_hi) } else { badge(self.t("检测中…", "Detecting…"), p.accent, p.card_hi) }))
            .child(tool_rows);

        // General / appearance / about
        let lang_zh = self.settings.language.eq_ignore_ascii_case("zh-CN");
        let mut lang_row = row().gap(px(6.));
        for (value, label) in [("zh-CN", "中文"), ("en-US", "English")] {
            let active = self.settings.language == value;
            lang_row = lang_row.child(
                div().id(SharedString::from(format!("lang-{value}"))).h(px(30.)).px(px(14.)).flex().items_center().rounded(px(8.)).cursor_pointer().text_size(px(12.5))
                    .when(active, |d| d.bg(rgb(p.accent)).text_color(rgb(p.on_accent)))
                    .when(!active, |d| d.bg(rgb(p.field)).border_1().border_color(rgb(p.border)).text_color(rgb(p.sub)).hover(|s| s.text_color(rgb(p.text))))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| { this.settings.language = value.into(); this.settings.save(); cx.notify(); })),
            );
        }
        let mut theme_row = row().gap(px(6.));
        for (value, label_zh, label_en) in [("dark", "深色", "Dark"), ("light", "浅色", "Light")] {
            let active = self.settings.theme == value;
            theme_row = theme_row.child(
                div().id(SharedString::from(format!("theme-{value}"))).h(px(30.)).px(px(14.)).flex().items_center().gap(px(6.)).rounded(px(8.)).cursor_pointer().text_size(px(12.5))
                    .when(active, |d| d.bg(rgb(p.accent)).text_color(rgb(p.on_accent)))
                    .when(!active, |d| d.bg(rgb(p.field)).border_1().border_color(rgb(p.border)).text_color(rgb(p.sub)).hover(|s| s.text_color(rgb(p.text))))
                    .child(if value == "dark" { "☾" } else { "☀" }).child(if zh { label_zh } else { label_en })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.theme = value.into();
                        gpui_component::Theme::change(if this.settings.light() { gpui_component::ThemeMode::Light } else { gpui_component::ThemeMode::Dark }, None, cx);
                        this.settings.save();
                        cx.notify();
                    })),
            );
        }
        let general_card = card(p).p(px(18.)).gap(px(12.))
            .child(self.panel_card(if zh { "界面与语言" } else { "Appearance & language" }, ""))
            .child(row().gap(px(24.)).flex_wrap()
                .child(self.field_with_label(if zh { "主题" } else { "Theme" }, theme_row, p))
                .child(self.field_with_label(if zh { "界面语言" } else { "Language" }, lang_row, p))
                .child(self.field_with_label(if zh { "格式筛选" } else { "Format filter" }, row().gap(px(8.)).h(px(32.)).items_center()
                    .child(text(format!("{} / {} {}", self.settings.enabled_formats.len(), FORMAT_GROUPS.len(), if zh { "组已启用" } else { "groups enabled" }), p.sub, 12.))
                    .child(self.btn_s("set-format-filter", if zh { "编辑…" } else { "Edit…" }, BtnKind::Secondary, true, cx, |s, _, cx| { s.modal = Some(Modal::FormatFilter); cx.notify(); })), p)))
            .child(hint(if zh { "语言即时切换界面标签；部分技术说明与错误详情保留中文原文，便于与原版日志对照。" } else { "Language switches UI labels immediately; some technical explanations remain in Chinese to match original logs." }, p))
            .child(self.toggle_row("set-close-to-tray", if zh { "关闭主窗口时最小化到系统托盘" } else { "Close main window to system tray" }, if zh { "队列继续在后台运行；从托盘菜单可显示主窗口 / 暂停继续 / 退出。托盘不可用时关闭窗口仍直接退出。" } else { "Queue keeps running; tray menu offers show / pause-resume / exit. Falls back to exit when the tray is unavailable." }, self.settings.close_to_tray, cx, |s, _, cx| s.toggle_option("close_to_tray", cx)))
            .child(self.callout(StatusKind::Info, if self.tray_available.as_ref().is_some_and(|f| f.load(Ordering::SeqCst)) {
                if zh { "系统托盘已启用：右键托盘图标可显示主窗口 / 暂停或继续队列 / 退出；双击托盘图标显示主窗口。" } else { "System tray is active: right-click for show / pause-resume / exit, double-click to show the window." }
            } else {
                if zh { "系统托盘当前不可用（初始化失败或非 Windows 会话）：关闭主窗口将直接退出程序。" } else { "System tray is unavailable in this session: closing the main window exits the application." }
            }));

        let batch_card = card(p).p(px(18.)).gap(px(12.))
            .child(self.panel_card(if zh { "批处理与性能" } else { "Batch & performance" }, ""))
            .child(row().gap(px(16.)).flex_wrap().items_end()
                .child(self.field_with_label(if zh { "并发任务数（1–128）" } else { "Concurrent jobs (1–128)" }, self.num_box("concurrency", 110., "", p), p))
                .child(self.field_with_label(if zh { "进程优先级" } else { "Process priority" }, self.select_field("set-priority", if zh { ["低 · Idle", "低于正常", "正常", "高于正常", "高 · High"][self.settings.priority.min(4) as usize] } else { ["Idle", "Below normal", "Normal", "Above normal", "High"][self.settings.priority.min(4) as usize] }, "priority", self.settings.priority.to_string(), cx), p)))
            .child(self.toggle_row("set-keep-awake", if zh { "转换期间保持系统唤醒" } else { "Keep system awake while converting" }, self.t("队列有任务运行时阻止睡眠，全部结束后恢复", "Prevents sleep while jobs run, restores afterwards"), self.settings.keep_awake, cx, |s, _, cx| s.toggle_option("keep_awake", cx)))
            .child(self.toggle_row("set-simd", if zh { "优先使用 SIMD 优化" } else { "Prefer SIMD-optimised helpers" }, self.t("记录原版兼容选项；本构建的 FFmpeg 由外部可执行文件自行调度 SIMD", "Stored for original-preset parity; FFmpeg selects its own SIMD"), self.settings.auto_use_simd, cx, |s, _, cx| s.toggle_option("auto_use_simd", cx)));

        let about_card = card(p).p(px(18.)).gap(px(8.))
            .child(self.panel_card(if zh { "关于" } else { "About" }, ""))
            .child(row().gap(px(10.)).items_center()
                .child(div().size(px(40.)).rounded(px(10.)).bg(rgb(p.accent)).flex().items_center().justify_center().text_color(rgb(p.on_accent)).text_size(px(18.)).font_weight(FontWeight::BOLD).child("图"))
                .child(col().gap(px(1.))
                    .child(bold(format!("FFmpegPictureUI · GPUI Edition {APP_VERSION}"), p.text, 13.5))
                    .child(hint(if zh { "基于原版 FFmpegPictureUI v1.6.0-rc5 的功能与界面重构，使用 Rust + GPUI；界面重新规划，功能语义对齐原版。" } else { "Functionality-preserving GPUI rewrite of FFmpegPictureUI v1.6.0-rc5 in Rust." }, p))))
            .child(micro(if zh { "许可 GPL-3.0-only（与原项目一致）· 原始项目 github.com/luoye-cpu/ffmpegPictureUI · 原版作者版权归其所有" } else { "License GPL-3.0-only · Original project github.com/luoye-cpu/ffmpegPictureUI" }, p));

        col().size_full().child(header)
            .child(div().flex().flex_col().flex_1().min_h_0().px(px(22.)).pb(px(16.))
                .child(self.scroll_area("settings-scroll", &self.settings_scroll, col().gap(px(14.)).pb(px(24.)).pr(px(12.)).max_w(px(1120.))
                    .child(dir_card).child(tools_card).child(batch_card).child(general_card).child(about_card))))
    }
}
