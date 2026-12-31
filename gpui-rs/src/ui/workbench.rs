use super::widgets::*;
use super::*;
use gpui_component::slider::Slider;

fn fmt_color(fmt: &str) -> u32 {
    match fmt {
        "jpg" => 0xf0a64b, "png" => 0x55c7a5, "webp" => 0x56a8f5, "avif" => 0xa78bfa,
        "jxl" => 0xe879c9, "tiff" => 0x9bb3c9, "jxr" => 0x6cc6e8, "gif" => 0xe9c46a,
        "apng" => 0x6fd6b0, "webm" => 0x8ab4f8, "dng" => 0xc0a080, _ => 0x9aa5b4,
    }
}

impl PictureUi {
    fn state_color(&self, state: JobState) -> u32 {
        let p = self.pal();
        match state {
            JobState::Pending => p.sub, JobState::Running => p.accent, JobState::Done => p.success,
            JobState::Failed => p.danger, JobState::Cancelled => p.warn,
        }
    }

    pub fn job_row(&self, idx: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let job = &self.queue[idx];
        let selected = self.selected_job == Some(idx);
        let state_color = self.state_color(job.state);
        let fc = fmt_color(&job.options.format);
        let ext = model::format_label(&job.options.format).to_string();
        let name = job.name();
        let parent = job.input.parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_default();
        let options_line = if job.state == JobState::Pending {
            format!("{} · {} · {}", model::format_label(&job.options.format), job.options.encoder_caption(), job.options.quality_label())
        } else if job.state == JobState::Running {
            let eta = if job.progress > 0.5 && job.elapsed_ms > 300 {
                let remain = (job.elapsed_ms as f64 / (job.progress as f64 / 100.0)) - job.elapsed_ms as f64;
                format!(" · {} {}", self.t("剩余约", "ETA"), human_time(remain.max(0.0) / 1000.0))
            } else { String::new() };
            format!("{} · {:.1}%{}{}", self.t("转换中", "Running"), job.progress, if job.speed.is_empty() { String::new() } else { format!(" · {}", job.speed.trim_start_matches("speed=")) }, eta)
        } else if job.state == JobState::Failed {
            job.error.lines().next().unwrap_or("失败").chars().take(90).collect::<String>()
        } else if job.state == JobState::Done {
            format!("{} → {} · {}", human_time(job.elapsed_ms as f64 / 1000.0), job.output.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), file_size_text(fs::metadata(&job.output).map(|m| m.len()).unwrap_or(0)))
        } else {
            format!("{} · {}", job.options.encoder_caption(), human_time(job.elapsed_ms as f64 / 1000.0))
        };
        let progress = job.progress.clamp(0.0, 100.0);
        let running = job.state == JobState::Running;
        let pct_label = match job.state {
            JobState::Running => format!("{progress:.0}%"),
            JobState::Done => human_time(job.elapsed_ms as f64 / 1000.0),
            JobState::Pending => human_time(job.duration).trim_start_matches("00:").to_string(),
            _ => String::new(),
        };
        let row = div().id(SharedString::from(format!("job-row-{idx}-{}", job.id))).flex().flex_row().items_center().gap(px(11.)).h(px(58.)).flex_shrink_0().px(px(12.)).rounded(px(9.)).cursor_pointer()
            .border_1().when(selected, |d| d.bg(rgb(p.selection)).border_color(rgb(p.accent))).when(!selected, |d| d.border_color(rgb(p.card)).hover(|s| s.bg(rgb(p.card_hi))))
            .child(div().w(px(42.)).h(px(38.)).flex_shrink_0().rounded(px(8.)).flex().items_center().justify_center().bg(rgb(p.card_hi)).text_color(rgb(fc)).text_size(px(10.5)).font_weight(FontWeight::BOLD).child(ext))
            .child(col().flex_1().min_w_0().gap(px(2.))
                .child(row().gap(px(6.))
                    .child(div().min_w_0().truncate().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(p.text)).child(name))
                    .child(dot(state_color, 6.))
                    .child(div().flex_shrink_0().text_size(px(11.)).text_color(rgb(state_color)).child(job.state.label(zh))))
                .child(div().min_w_0().truncate().text_size(px(11.)).text_color(rgb(if job.state == JobState::Failed { p.danger } else { p.sub })).child(options_line))
                .child(if running {
                    div().h(px(3.)).w_full().rounded_full().bg(rgb(p.chip)).child(div().h_full().rounded_full().bg(rgb(p.accent)).w(relative(progress / 100.0))).into_any_element()
                } else if job.state == JobState::Failed && !job.error.is_empty() {
                    div().min_w_0().truncate().text_size(px(10.5)).text_color(rgb(p.danger)).child(if zh { "点击查看错误日志 →" } else { "Click to view error log →" }).into_any_element()
                } else if !job.warnings.is_empty() || !job.options.allow_overwrite && job.state == JobState::Pending {
                    div().min_w_0().truncate().text_size(px(10.5)).text_color(rgb(p.warn)).child(format!("⚠ {}", job.warnings.first().cloned().unwrap_or_else(|| if zh { "不覆盖已有文件" } else { "Do not overwrite existing files" }.into()))).into_any_element()
                } else {
                    div().min_w_0().truncate().text_size(px(10.5)).text_color(rgb(p.faint)).child(parent).into_any_element()
                }))
            .child(div().w(px(54.)).flex_shrink_0().text_right().text_size(px(11.5)).text_color(rgb(p.sub)).child(pct_label))
            .child(div().id(SharedString::from(format!("job-del-{idx}-{}", job.id))).w(px(22.)).h(px(22.)).flex().items_center().justify_center().rounded(px(5.)).text_color(rgb(p.faint))
                .when(job.state != JobState::Running, |d| d.cursor_pointer().hover(|s| s.bg(rgb(p.chip)).text_color(rgb(p.danger))))
                .when(job.state == JobState::Running, |d| d.opacity(0.3))
                .child("×")
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.queue.get(idx).is_some_and(|j| j.state != JobState::Running) { this.remove_job(idx, cx); }
                })))
            .on_click(cx.listener(move |this, _, _, cx| {
                if idx < this.queue.len() {
                    this.selected_job = Some(idx);
                    this.work_tab = WorkTab::Details;
                    this.detail_scroll.set_offset(Default::default());
                    cx.notify();
                }
            }));
        row
    }

    pub fn remove_job(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx >= self.queue.len() || self.queue[idx].state == JobState::Running { return; }
        self.queue.remove(idx);
        if self.running.is_empty() && self.selected_job.is_none() { self.selected_job = None; }
        self.selected_job = if self.queue.is_empty() { None } else {
            let sel = self.selected_job.unwrap_or(0);
            Some(if sel > idx { sel - 1 } else { sel }.min(self.queue.len() - 1))
        };
        self.analysis.remove(&0);
        cx.notify();
    }

    pub fn clear_finished(&mut self, cx: &mut Context<Self>) {
        let before = self.queue.len();
        self.queue.retain(|j| !matches!(j.state, JobState::Done | JobState::Failed | JobState::Cancelled));
        if self.queue.len() != before {
            self.selected_job = if self.queue.is_empty() { None } else { Some(0) };
            self.set_status(StatusKind::Info, format!("{} {}", self.t("已移除已完成任务", "Removed finished jobs"), before - self.queue.len()));
        }
        cx.notify();
    }

    pub fn clear_queue_all(&mut self, cx: &mut Context<Self>) {
        if self.running.is_empty() {
            self.queue.clear(); self.selected_job = None; self.analysis.clear();
            self.set_status(StatusKind::Info, self.t("队列已清空", "Queue cleared"));
        } else {
            self.queue.retain(|j| j.state == JobState::Running);
            self.selected_job = if self.queue.is_empty() { None } else { Some(0) };
            self.set_status(StatusKind::Warning, self.t("仅清空了非运行任务；运行中的任务继续", "Cleared non-running jobs only"));
        }
        cx.notify();
    }

    fn ensure_preview(&mut self, idx: usize) {
        let Some(job) = self.queue.get(idx) else { return };
        if !job.command.is_empty() || job.state == JobState::Running { return; }
        let settings = self.settings.clone();
        let input = job.input.clone(); let output = job.output.clone(); let options = job.options.clone();
        match engine::preview(&settings, &input, &output, &options) {
            Ok((cmd, probe, warns)) => {
                if let Some(job) = self.queue.get_mut(idx) {
                    job.command = cmd; job.warnings = warns;
                    if job.probe.is_none() { job.duration = probe.duration; job.probe = Some(probe); }
                }
            }
            Err(e) => { if let Some(job) = self.queue.get_mut(idx) { job.command = format!("（预览不可用：{e}）"); job.error = e; } }
        }
    }

    fn overall_progress(&self) -> f32 {
        if self.queue.is_empty() { return 0.0; }
        let total: f32 = self.queue.len() as f32;
        let sum: f32 = self.queue.iter().map(|j| match j.state { JobState::Done => 100.0, JobState::Running => j.progress, _ => 0.0 }).sum();
        sum / total
    }

    pub fn workbench_page(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let o = self.options.clone();
        let pending = self.queue.iter().filter(|j| j.state == JobState::Pending).count();
        let running = self.running.len();
        let failed = self.queue.iter().filter(|j| j.state == JobState::Failed).count();
        let done = self.queue.iter().filter(|j| j.state == JobState::Done).count();
        let warnings = self.queue.iter().filter(|j| !j.warnings.is_empty() && j.state != JobState::Failed).count();
        let can_start = !self.queue.is_empty() && (pending > 0 || (running == 0 && (done + failed > 0)));
        let overall = self.overall_progress();

        // ── Header ──
        let header = row().flex_shrink_0().px(px(22.)).pt(px(16.)).pb(px(12.)).gap(px(8.))
            .child(section_title(if zh { "转换工作台" } else { "Conversion workbench" }, if zh { "选择格式、调整质量、把文件拖进来，然后开始转换" } else { "Pick a format, tune quality, drop files in and start" }, p))
            .child(div().flex_1())
            .child(self.btn("wb-add-files", format!("＋ {}", self.t("添加文件", "Add files")), BtnKind::Secondary, true, cx, |s, w, cx| s.add_files_click(false, w, cx)))
            .child(self.btn("wb-add-folder", format!("▱ {}", self.t("添加文件夹", "Add folder")), BtnKind::Secondary, true, cx, |s, w, cx| s.add_files_click(true, w, cx)))
            .child(self.btn("wb-start", format!("▶ {}", self.t("开始转换", "Start")), BtnKind::Primary, can_start, cx, |s, _, cx| s.start_queue(cx)))
            .child(self.btn("wb-pause", if self.paused { self.t("继续派发", "Resume") } else { self.t("暂停派发", "Pause") }, BtnKind::Ghost, !self.queue.is_empty() && (running > 0 || pending > 0), cx, |s, _, cx| s.pause_queue(cx)))
            .child(self.btn("wb-stop", format!("■ {}", self.t("停止", "Stop")), BtnKind::Danger, running > 0 || pending > 0, cx, |s, _, cx| s.stop_queue(cx)));

        // ── Left quick settings ──
        let lossless_locked = is_lossless_format(&o.format) || o.jpeg_encoder == "EntropyOnly";
        let mut quick_modes = row().gap(px(5.));
        for (val, lzh, len) in [("static", "静态", "Still"), ("animation", "动图", "Motion"), ("raw", "RAW", "RAW")] {
            let active = o.mode == val;
            quick_modes = quick_modes.child(
                div().id(SharedString::from(format!("qmode-{val}"))).flex_1().h(px(28.)).flex().items_center().justify_center().rounded(px(7.)).cursor_pointer().text_size(px(12.))
                    .when(active, |d| d.bg(rgb(p.accent)).text_color(rgb(p.on_accent)).font_weight(FontWeight::SEMIBOLD))
                    .when(!active, |d| d.text_color(rgb(p.sub)).hover(|s| s.bg(rgb(p.card_hi)).text_color(rgb(p.text))))
                    .child(if zh { lzh } else { len })
                    .on_click(cx.listener(move |this, _, window, cx| this.choose("mode", val, window, cx))),
            );
        }
        let mut quick_formats = row().flex_wrap().gap(px(6.));
        for &(value, label, _) in model::FORMATS {
            if o.mode == "raw" && !matches!(value, "dng" | "tiff" | "jpg" | "png" | "avif" | "jxl" | "bmp") { continue; }
            if o.mode != "animation" && value == "webm" { continue; }
            let active = o.format == value;
            quick_formats = quick_formats.child(
                div().id(SharedString::from(format!("qfmt-{value}"))).w(px(79.)).h(px(36.)).flex().flex_col().items_center().justify_center().rounded(px(7.)).cursor_pointer().border_1()
                    .when(active, |d| d.bg(rgb(p.accent_soft)).border_color(rgb(p.accent)).text_color(rgb(p.accent)))
                    .when(!active, |d| d.border_color(rgb(p.border)).bg(rgb(p.field)).text_color(rgb(p.sub)).hover(|s| s.border_color(rgb(p.border_hi)).text_color(rgb(p.text))))
                    .child(div().text_size(px(12.)).font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }).child(label))
                    .child(div().text_size(px(9.)).line_height(px(11.)).text_color(rgb(p.faint)).child(format!(".{}", engine::encode_ext(value))))
                    .on_click(cx.listener(move |this, _, window, cx| this.choose("format", value, window, cx))),
            );
        }
        let output_dir_input = div().flex().flex_row().items_center().gap(px(6.))
            .child(self.field_surface(&self.inputs["output_dir"], cx))
            .child(self.btn_s("wb-out-browse", "…", BtnKind::Secondary, true, cx, |s, w, cx| {
                let dialog = rfd::AsyncFileDialog::new().set_title(s.t("选择输出目录", "Choose output folder"));
                dialogs::folder(dialog, w, cx, |this, path, window, cx| {
                    this.settings.output_dir = path.to_string_lossy().to_string();
                    this.set_input("output_dir", this.settings.output_dir.clone(), window, cx);
                    this.sync_pending();
                    cx.notify();
                });
            }))
            .child(self.btn_s("wb-out-clear", "⟲", BtnKind::Ghost, !self.settings.output_dir.is_empty(), cx, |s, w, cx| {
                s.settings.output_dir.clear(); s.set_input("output_dir", String::new(), w, cx); s.sync_pending(); cx.notify();
            }));
        let quality_disabled = lossless_locked;
        let summary_chips = row().flex_wrap().gap(px(5.))
            .child(badge(format!("色彩 · {}", if o.use_advanced_color { quick_color_name(&o.color_space) } else { "自动".into() }), p.sub, p.chip))
            .child(badge(format!("元数据 · {}", if o.metadata_mode == "StripAll" { "剥离" } else { "保留" }), p.sub, p.chip))
            .child(badge(format!("最长边 · {}", if o.enable_max_dimension { format!("{} px", o.max_dimension) } else { "原始".into() }), p.sub, p.chip))
            .child(badge(format!("并发 · {}", self.settings.concurrency), p.sub, p.chip));
        let left_content = col().gap(px(12.)).p(px(16.)).pb(px(24.))
            .child(col().gap(px(5.)).child(text(self.t("模式", "Mode"), p.sub, 11.5)).child(quick_modes))
            .child(col().gap(px(6.)).child(text(self.t("输出格式", "Output format"), p.sub, 11.5)).child(quick_formats))
            .child(col().gap(px(5.)).child(text(self.t("编码器", "Encoder"), p.sub, 11.5)).child(self.select_field("wb-encoder", o.encoder_caption(), "encoder", o.encoder_caption(), cx)))
            .child(col().gap(px(5.))
                .child(row().child(text(if quality_disabled { if zh { "质量（已锁定）" } else { "Quality (locked)" } } else { if zh { "质量" } else { "Quality" } }, p.sub, 11.5)))
                .child(row().gap(px(8.)).items_center()
                    .child(div().flex_1().min_w(px(80.)).h(px(24.)).flex().items_center().when(quality_disabled, |d| d.opacity(0.35)).child(Slider::new(&self.quality_slider).disabled(quality_disabled)))
                    .child(self.num_box("quality", 62., "", p)))
                .child(div().min_w_0().truncate().text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(p.accent)).child(o.quality_label())))
            .child(divider(p))
            .child(col().gap(px(5.)).child(text(self.t("输出目录", "Output folder"), p.sub, 11.5)).child(output_dir_input)
                .child(micro(if self.settings.output_dir.is_empty() { self.t("留空：输出到源文件所在目录", "Empty: output beside the source") } else { self.settings.preserve_structure.then_some("保留输入目录结构").unwrap_or("扁平输出到该目录") }, p)))
            .child(self.toggle_row("wb-preserve", self.t("保留目录结构", "Keep folder structure"), self.t("仅当设置了输出目录时生效", "Only with an output folder"), self.settings.preserve_structure, cx, |s, _, cx| { s.settings.preserve_structure = !s.settings.preserve_structure; s.sync_pending(); cx.notify(); }))
            .child(divider(p))
            .child(summary_chips)
            .child(self.btn("wb-open-params", format!("{} →", self.t("全部参数", "All parameters")), BtnKind::Secondary, true, cx, |s, _, cx| { s.page = Page::Parameters; cx.notify(); }))
            .child(divider(p))
            .child(col().gap(px(2.)).child(micro(self.t("当前设置", "Current setup"), p)).child(text(format!("{} · {}", o.encoder_caption(), o.quality_label()), p.sub, 11.5)));
        let left_card = card(p).w(px(348.)).flex_shrink_0().h_full()
            .child(row().flex_shrink_0().px(px(16.)).py(px(12.)).gap(px(8.)).border_b_1().border_color(rgb(p.border))
                .child(dot(p.accent, 6.)).child(bold(self.t("输出设置", "Output settings"), p.text, 13.5)).child(div().flex_1()).child(badge(model::format_label(&o.format), fmt_color(&o.format), p.card_hi)))
            .child(self.scroll_area("wb-left-scroll", &self.work_scroll, left_content));

        // ── Right queue + details ──
        let filtered: Vec<usize> = self.queue.iter().enumerate().filter(|(_, j)| match self.queue_filter {
            1 => j.state == JobState::Failed,
            2 => !j.warnings.is_empty() || j.state == JobState::Failed,
            _ => true,
        }).map(|(i, _)| i).collect();
        let mut list = col().gap(px(5.)).p(px(10.));
        if self.queue.is_empty() {
            list = list.child(
                div().flex().flex_col().items_center().justify_center().gap(px(10.)).py(px(52.)).px(px(20.))
                    .child(div().size(px(58.)).rounded(px(16.)).bg(rgb(p.card_hi)).border_1().border_color(rgb(p.border_hi)).flex().items_center().justify_center().text_color(rgb(p.accent)).text_size(px(25.)).child("▣"))
                    .child(bold(self.t("把图片或文件夹拖到这里", "Drop images or folders here"), p.text, 16.))
                    .child(hint(self.t("或点击左上角「添加文件」。队列为空时不会启动转换。", "Or click Add files above. Nothing runs until you press Start."), p))
                    .child(row().gap(px(8.)).mt(px(4.))
                        .child(self.btn("empty-add-files", self.t("添加文件", "Add files"), BtnKind::Primary, true, cx, |s, w, cx| s.add_files_click(false, w, cx)))
                        .child(self.btn("empty-add-folder", self.t("添加文件夹", "Add folder"), BtnKind::Secondary, true, cx, |s, w, cx| s.add_files_click(true, w, cx))))
            );
        } else if filtered.is_empty() {
            list = list.child(div().py(px(34.)).flex().justify_center().child(hint(self.t("当前筛选条件下没有任务", "No jobs match this filter"), p)));
        } else {
            for idx in filtered { list = list.child(self.job_row(idx, cx)); }
        }
        let mut filters = row().gap(px(3.)).p(px(3.)).rounded(px(8.)).bg(rgb(p.field)).border_1().border_color(rgb(p.border));
        for (i, zh_l, en_l, count) in [(0usize, "全部", "All", self.queue.len()), (1, "失败", "Failed", failed), (2, "警告", "Warnings", warnings)] {
            let active = self.queue_filter == i;
            let label = if zh { zh_l } else { en_l };
            filters = filters.child(
                div().id(SharedString::from(format!("qfilter-{i}"))).h(px(22.)).px(px(9.)).flex().items_center().rounded(px(6.)).cursor_pointer().text_size(px(11.))
                    .when(active, |d| d.bg(rgb(p.accent_soft)).text_color(rgb(p.accent)))
                    .when(!active, |d| d.text_color(rgb(p.sub)).hover(|s| s.text_color(rgb(p.text))))
                    .child(format!("{label} {count}"))
                    .on_click(cx.listener(move |this, _, _, cx| { this.queue_filter = i; cx.notify(); })),
            );
        }
        let queue_header = row().flex_shrink_0().px(px(14.)).py(px(10.)).gap(px(9.)).border_b_1().border_color(rgb(p.border))
            .child(bold(self.t("转换队列", "Queue"), p.text, 13.5))
            .child(micro(format!("{} {}", self.queue.len(), self.t("个文件", "files")), p))
            .child(filters)
            .child(div().flex_1())
            .child(self.btn_s("q-clear-finished", self.t("清除已完成", "Clear finished"), BtnKind::Ghost, self.queue.iter().any(|j| matches!(j.state, JobState::Done | JobState::Failed | JobState::Cancelled)), cx, |s, _, cx| s.clear_finished(cx)))
            .child(self.btn_s("q-clear-all", self.t("清空队列", "Clear all"), BtnKind::Ghost, !self.queue.is_empty(), cx, |s, _, cx| s.clear_queue_all(cx)));
        let mut footer = row().flex_shrink_0().px(px(14.)).py(px(9.)).gap(px(8.)).border_t_1().border_color(rgb(p.border)).bg(rgb(p.card))
            .child(self.btn_s("foot-add-files", format!("＋ {}", self.t("添加文件", "Add files")), BtnKind::Secondary, true, cx, |s, w, cx| s.add_files_click(false, w, cx)))
            .child(self.btn_s("foot-add-folder", format!("▱ {}", self.t("文件夹", "Folder")), BtnKind::Secondary, true, cx, |s, w, cx| s.add_files_click(true, w, cx)))
            .child(self.btn_s("foot-remove", self.t("移除选中", "Remove selected"), BtnKind::Ghost, self.selected_job.is_some_and(|i| self.queue.get(i).is_some_and(|j| j.state != JobState::Running)), cx, |s, _, cx| {
                if let Some(i) = s.selected_job { s.remove_job(i, cx); }
            }))
            .child(div().flex_1().min_w(px(20.)))
            .child(micro(self.t("并发", "Concurrency"), p))
            .child(self.btn_s("foot-conc-dec", "−", BtnKind::Secondary, self.settings.concurrency > 1, cx, |s, w, cx| { s.settings.concurrency = s.settings.concurrency.saturating_sub(1).max(1); s.set_input("concurrency", s.settings.concurrency.to_string(), w, cx); }))
            .child(div().w(px(24.)).flex().justify_center().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(p.text)).child(self.settings.concurrency.to_string()))
            .child(self.btn_s("foot-conc-inc", "+", BtnKind::Secondary, self.settings.concurrency < 128, cx, |s, w, cx| { s.settings.concurrency = (s.settings.concurrency + 1).min(128); s.set_input("concurrency", s.settings.concurrency.to_string(), w, cx); s.dispatch(cx); }))
            .child(div().w(px(1.)).h(px(18.)).bg(rgb(p.border)).mx(px(3.)))
            .child(div().w(px(130.)).h(px(5.)).rounded_full().bg(rgb(p.chip)).child(div().h_full().rounded_full().bg(rgb(p.accent)).w(relative(overall / 100.0))))
            .child(text(format!("{:.0}%", overall), p.sub, 11.5))
            .child(text(format!("{} {} / {}", self.t("完成", "done"), done, self.queue.len()), p.faint, 11.));
        let _ = queue_header;
        let queue_card = card(p).flex_1().min_h_0()
            .child(queue_header)
            .child(self.scroll_area("queue-list-scroll", &self.queue_scroll, list))
            .child(footer);

        col().size_full().child(header)
            .child(div().flex().flex_row().flex_1().min_h_0().gap(px(14.)).px(px(22.)).pb(px(16.)).child(left_card).child(
                col().flex_1().min_w_0().min_h_0().gap(px(12.)).child(queue_card).child(self.detail_card(&o, cx)),
            ))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                let paths: Vec<PathBuf> = paths.paths().to_vec();
                this.handle_drop(paths, window, cx);
            }))
    }

    fn detail_card(&mut self, o: &Options, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let sel = self.selected_job.filter(|i| *i < self.queue.len());
        if let Some(idx) = sel {
            if self.queue[idx].state == JobState::Pending || self.queue[idx].command.is_empty() {
                self.ensure_preview(idx);
            }
        }
        let mut tabs = row().gap(px(3.));
        for (i, lzh, len) in [(0usize, "详情", "Details"), (1, "命令", "Command"), (2, "日志", "Log")] {
            let active = matches!((self.work_tab, i), (WorkTab::Details, 0) | (WorkTab::Command, 1) | (WorkTab::Log, 2));
            tabs = tabs.child(
                div().id(SharedString::from(format!("dt-tab-{i}"))).h(px(26.)).px(px(11.)).flex().items_center().rounded(px(7.)).cursor_pointer().text_size(px(12.))
                    .when(active, |d| d.bg(rgb(p.accent_soft)).text_color(rgb(p.accent)).font_weight(FontWeight::SEMIBOLD))
                    .when(!active, |d| d.text_color(rgb(p.sub)).hover(|s| s.bg(rgb(p.card_hi)).text_color(rgb(p.text))))
                    .child(if zh { lzh } else { len })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.work_tab = match i { 0 => WorkTab::Details, 1 => WorkTab::Command, _ => WorkTab::Log };
                        cx.notify();
                    })),
            );
        }
        let selected_name = sel.map(|i| self.queue[i].name()).unwrap_or_default();
        let header = row().flex_shrink_0().px(px(14.)).h(px(42.)).gap(px(10.)).border_b_1().border_color(rgb(p.border))
            .child(tabs)
            .child(div().min_w_0().truncate().text_size(px(11.5)).text_color(rgb(p.faint)).child(selected_name))
            .child(div().flex_1())
            .when_some(sel, |d, idx| {
                let job = &self.queue[idx];
                let copy_cmd = job.command.clone();
                let copy_log = job.log.iter().cloned().collect::<Vec<_>>().join("\n");
                d.child(self.btn_s("dt-copy-cmd", self.t("复制命令", "Copy command"), BtnKind::Ghost, !copy_cmd.is_empty(), cx, move |s, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy_cmd.clone()));
                    s.set_status(StatusKind::Success, s.t("命令已复制", "Command copied"));
                }))
                .child(self.btn_s("dt-copy-log", self.t("复制日志", "Copy log"), BtnKind::Ghost, !copy_log.is_empty(), cx, move |s, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy_log.clone()));
                    s.set_status(StatusKind::Success, s.t("日志已复制", "Log copied"));
                }))
                .child(self.btn_s("dt-open-loc", self.t("打开位置", "Open location"), BtnKind::Ghost, job.output.exists() || job.input.exists(), cx, move |s, _, _| {
                    if let Some(j) = s.queue.get(idx) {
                        let target = if j.output.exists() { j.output.clone() } else { j.input.clone() };
                        open_location(&target);
                    }
                }))
            });
        let body: AnyElement = match (sel, self.work_tab) {
            (None, _) => div().flex().flex_1().items_center().justify_center().child(hint(self.t("选择队列中的任务以查看详情、命令与执行日志", "Select a job to inspect details, command and log"), p)).into_any_element(),
            (Some(idx), WorkTab::Details) => self.detail_tab(idx, cx).into_any_element(),
            (Some(idx), WorkTab::Command) => {
                let cmd = self.queue.get(idx).map(|j| j.command.clone()).unwrap_or_default();
                div().id("dt-cmd-scroll").flex().flex_1().min_h_0().overflow_y_scroll().p(px(14.))
                    .child(mono(cmd, p.text, 11.5).line_height(px(18.))).into_any_element()
            }
            (Some(idx), WorkTab::Log) => {
                let lines: Vec<String> = self.queue.get(idx).map(|j| j.log.iter().cloned().collect()).unwrap_or_default();
                let mut c = col().gap(px(1.)).p(px(12.));
                if lines.is_empty() {
                    c = c.child(hint(self.t("尚无日志。开始转换后这里会实时显示 FFmpeg / 外部编码器输出。", "No log yet. Encoder output appears here while a job runs."), p));
                } else {
                    for line in lines {
                        let color = if line.contains('❌') || line.contains("失败") || line.contains("Error") { p.danger }
                        else if line.contains('⚠') || line.contains("WARN") { p.warn }
                        else if line.starts_with("$ ") { p.accent }
                        else if line.starts_with("✅") { p.success }
                        else { p.sub };
                        c = c.child(text(line, color, 11.).font_family("Cascadia Mono").line_height(px(17.)));
                    }
                }
                div().id("dt-log-scroll").flex().flex_1().min_h_0().overflow_y_scroll().child(c).into_any_element()
            }
        };
        let _ = o;
        card(p).h(px(224.)).flex_shrink_0().child(header).child(body)
    }

    fn detail_tab(&mut self, idx: usize, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let job = &self.queue[idx];
        let mut left = col().gap(px(5.)).flex_1().min_w_0();
        let kv = |k: &'static str, v: String, color: u32, p: Palette| -> Div {
            row().items_start().gap(px(8.)).child(div().w(px(68.)).flex_shrink_0().text_size(px(11.)).text_color(rgb(p.faint)).child(k)).child(div().flex_1().min_w_0().text_size(px(11.5)).text_color(rgb(color)).child(v))
        };
        left = left
            .child(kv(self.t("输入", "Input"), job.input.to_string_lossy().to_string(), p.text, p))
            .child(kv(self.t("输出", "Output"), job.output.to_string_lossy().to_string(), p.text, p))
            .child(kv(self.t("状态", "State"), format!("{} · {}{}", job.state.label(zh), model::format_label(&job.options.format), if job.state == JobState::Running { format!(" · {:.1}%", job.progress) } else { String::new() }), self.state_color(job.state), p));
        if let Some(info) = &job.probe {
            left = left.child(kv(self.t("源信息", "Source"), format!("{}×{} · {} · {} · {}{}", info.width, info.height, info.codec, info.pix_fmt, file_size_text(info.size), if info.duration > 0.5 { format!(" · {}", human_time(info.duration)) } else { String::new() }), p.sub, p));
        }
        if job.elapsed_ms > 0 {
            left = left.child(kv(self.t("耗时", "Elapsed"), format!("{} · {}", human_time(job.elapsed_ms as f64 / 1000.0), job.options.encoder_caption()), p.sub, p));
        }
        let warn_text = if job.state == JobState::Failed { job.error.clone() } else { job.warnings.join(" · ") };
        if !warn_text.is_empty() {
            left = left.child(kv(if job.state == JobState::Failed { self.t("错误", "Error") } else { self.t("提示", "Notice") }, warn_text, if job.state == JobState::Failed { p.danger } else { p.warn }, p));
        }
        if let Some(text) = self.analysis.get(&job.id) {
            left = left.child(kv(self.t("质量", "Quality"), text.replace('\n', "  ·  "), p.accent, p));
        }
        let output_exists = job.output.exists();
        let input_path = job.input.clone();
        let output_path = job.output.clone();
        let job_id = job.id;
        let analyzing = self.analysis_running.contains(&job_id);
        let actions = row().flex_wrap().gap(px(6.))
            .child(self.btn_s("dt-analyze", if analyzing { self.t("分析中…", "Analysing…") } else { self.t("质量分析 SSIM / PSNR", "Analyse SSIM / PSNR") }, BtnKind::Secondary, output_exists && !analyzing && matches!(job.state, JobState::Done | JobState::Failed) || output_exists && job.state == JobState::Done, cx, move |s, _, cx| s.start_analysis(job_id, cx)))
            .child(self.btn_s("dt-edit-meta", self.t("编辑输出元数据", "Edit output metadata"), BtnKind::Secondary, output_exists, cx, move |s, w, cx| s.open_metadata_for(output_path.clone(), w, cx)))
            .child(self.btn_s("dt-edit-input", self.t("编辑源文件元数据", "Edit source metadata"), BtnKind::Ghost, input_path.exists(), cx, move |s, w, cx| s.open_metadata_for(input_path.clone(), w, cx)));
        div().flex().flex_row().gap(px(14.)).flex_1().min_h_0()
            .child(div().id("dt-details-scroll").flex().flex_col().flex_1().min_w_0().overflow_y_scroll().p(px(14.))
                .child(left).child(div().h(px(8.))).child(actions))
    }

    pub fn start_analysis(&mut self, job_id: u64, cx: &mut Context<Self>) {
        let Some(job) = self.queue.iter().find(|j| j.id == job_id) else { return };
        if !job.output.exists() { self.set_status(StatusKind::Warning, self.t("输出文件尚未生成", "Output file not found")); return; }
        if !self.analysis_running.insert(job_id) { return; }
        let settings = self.settings.clone();
        let input = job.input.clone(); let output = job.output.clone();
        self.set_status(StatusKind::Info, self.t("正在进行 SSIM / PSNR 分析…", "Running SSIM / PSNR analysis…"));
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { engine::analyze_quality(&settings, &input, &output) }).await;
            let _ = this.update(cx, |this, cx| {
                this.analysis_running.remove(&job_id);
                match result {
                    Ok(text) => { this.analysis.insert(job_id, text); this.set_status(StatusKind::Success, this.t("质量分析完成", "Quality analysis finished")); }
                    Err(e) => this.set_status(StatusKind::Error, e),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub fn handle_drop(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        match self.page {
            Page::Metadata => {
                if let Some(p) = paths.into_iter().find(|p| p.is_file()) {
                    self.meta_file = Some(p);
                    self.load_metadata_for_selected(window, cx);
                }
            }
            Page::GainMap => {
                for p in paths {
                    if p.is_file() { if self.gm_sdr.is_none() { self.gm_sdr = Some(p); } else { self.gm_hdr = Some(p); } }
                }
                cx.notify();
            }
            Page::Presets => {
                if let Some(p) = paths.into_iter().find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))) {
                    self.import_preset_from(&p, cx);
                }
            }
            _ => self.add_paths(paths, window, cx),
        }
    }
}

fn quick_color_name(s: &str) -> String { if s == "auto" || s.is_empty() { "自动".into() } else { s.to_string() } }

fn open_location(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("explorer.exe");
        cmd.raw_arg(format!("/select,\"{}\"", path.display()));
        cmd.spawn().ok();
    }
}
