use super::widgets::*;
use super::*;

impl PictureUi {
    fn gm_pick(&mut self, sdr: bool, window: &mut Window, cx: &mut Context<Self>) {
        let title = if sdr { self.t("选择 SDR 底图", "Choose SDR base") } else { self.t("选择 HDR 参考图", "Choose HDR reference") };
        let dialog = rfd::AsyncFileDialog::new().set_title(title);
        dialogs::file(dialog, window, cx, move |this, path, _, cx| {
            if sdr { this.gm_sdr = Some(path); } else { this.gm_hdr = Some(path); }
            this.gm_log.clear();
            cx.notify();
        });
    }

    pub(crate) fn gm_add_pair(&mut self, cx: &mut Context<Self>) {
        let (Some(sdr), Some(hdr)) = (self.gm_sdr.clone(), self.gm_hdr.clone()) else {
            self.set_status(StatusKind::Warning, self.t("请先为 SDR 与 HDR 槽各选择一个文件", "Choose both an SDR base and an HDR reference"));
            cx.notify();
            return;
        };
        let ext = match self.gm_format.as_str() { "avif" => "avif", "jxl" => "jxl", _ => "jpg" };
        let stem = sdr.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let file_name = format!("{stem}_ultrahdr.{ext}");
        let out_dir = if self.settings.output_dir.trim().is_empty() {
            sdr.parent().unwrap_or_else(|| Path::new(".")).to_path_buf()
        } else { PathBuf::from(self.settings.output_dir.trim()) };
        let output = out_dir.join(file_name);
        let pair = GmPair { sdr: sdr.clone(), hdr: hdr.clone(), state: JobState::Pending, progress: 0.0, message: self.t("等待合成", "Waiting").into(), output };
        self.gm_pairs.push(pair);
        self.gm_log.push(format!("配对已加入：{} + {}", sdr.display(), hdr.display()));
        self.gm_sdr = None; self.gm_hdr = None;
        cx.notify();
    }

    pub(crate) fn gm_start(&mut self, cx: &mut Context<Self>) {
        if self.gm_pairs.is_empty() {
            self.set_status(StatusKind::Warning, self.t("合成队列为空", "Compose queue is empty"));
            cx.notify();
            return;
        }
        let use_native = crate::native::available();
        if !use_native && self.gm_format != "jpg" {
            let msg = self.t("原版引擎宿主不可用：内置回退合成仅支持 JPEG Ultra HDR", "Original engine host is unavailable: built-in fallback only supports JPEG Ultra HDR");
            self.gm_log.push(format!("❌ {msg}"));
            self.set_status(StatusKind::Error, msg);
            cx.notify();
            return;
        }
        let peak = {
            let s = self.gm_peak_nits.trim();
            if s.is_empty() { None } else {
                match s.parse::<u32>() {
                    Ok(v) if (100..=10000).contains(&v) => Some(v),
                    _ => {
                        let msg = self.t("HDR 峰值亮度必须是 100–10000 之间的整数（留空 = auto）", "HDR peak nits must be an integer in 100–10000 (empty = auto)");
                        self.set_status(StatusKind::Error, msg);
                        cx.notify();
                        return;
                    }
                }
            }
        };
        let params = crate::ultrahdr::ComposeParams {
            base_quality: self.gm_base_quality,
            gain_quality: self.gm_gain_quality,
            peak_nits: peak,
            multichannel: self.gm_multichannel,
            downsample: self.gm_downsample,
            metadata: self.gm_metadata.clone(),
            base_gamut: self.gm_base_gamut.clone(),
            hdr_transfer: None,
        };
        let settings = self.settings.clone();
        let compose_format = self.gm_format.clone();
        let compose_encoder = self.gm_encoder.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.gm_cancel = Some(cancel.clone());
        self.gm_running = true;
        self.gm_log.clear();
        let waiting_label = self.t("等待合成", "Waiting").to_string();
        for p in &mut self.gm_pairs { p.state = JobState::Pending; p.progress = 0.0; p.message = waiting_label.clone(); }
        // recompute outputs for the current format (JPEG only in this build)
        let out_dir = if self.settings.output_dir.trim().is_empty() { None } else { Some(PathBuf::from(self.settings.output_dir.trim())) };
        for p in &mut self.gm_pairs {
            let stem = p.sdr.file_stem().unwrap_or_default().to_string_lossy().to_string();
            let dir = out_dir.clone().unwrap_or_else(|| p.sdr.parent().unwrap_or_else(|| Path::new(".")).to_path_buf());
            let ext = match self.gm_format.as_str() { "avif" => "avif", "jxl" => "jxl", _ => "jpg" };
            p.output = dir.join(format!("{stem}_ultrahdr.{ext}"));
        }
        let pairs: Vec<(usize, PathBuf, PathBuf, PathBuf)> = self.gm_pairs.iter().enumerate().map(|(i, p)| (i, p.sdr.clone(), p.hdr.clone(), p.output.clone())).collect();
        self.gm_log.push(format!("开始合成 {} 个配对…", pairs.len()));
        self.set_status(StatusKind::Info, self.t("正在合成 Ultra HDR JPEG…", "Composing Ultra HDR JPEG…"));
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move {
                let mut logs: Vec<String> = vec![];
                let mut outcomes: Vec<(usize, Result<(), String>)> = vec![];
                for (i, sdr, hdr, output) in pairs {
                    if cancel.load(Ordering::Relaxed) {
                        outcomes.push((i, Err("已取消".into())));
                        continue;
                    }
                    logs.push(format!("── 配对 {}：{} + {}", i + 1, sdr.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), hdr.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()));
                    let mut cb = |line: String| { logs.push(line); };
                    let res = if use_native {
                        let spec = crate::native::HostCompose {
                            sdr_path: sdr.to_string_lossy().to_string(),
                            hdr_path: hdr.to_string_lossy().to_string(),
                            output_path: output.to_string_lossy().to_string(),
                            format: match compose_format.as_str() { "avif" => "avif", "jxl" => "jxl", _ => "jpg" }.into(),
                            encoder: compose_encoder.clone(),
                            metadata: params.metadata.clone(),
                            base_quality: params.base_quality as i32,
                            gain_quality: params.gain_quality as i32,
                            peak_nits: params.peak_nits.unwrap_or(0) as i32,
                            multi_channel: params.multichannel,
                            downsample: params.downsample as i32,
                            base_gamut: params.base_gamut.clone(),
                        };
                        crate::native::run_compose(&settings, &spec, &cancel, &mut cb)
                    } else {
                        crate::ultrahdr::compose_jpeg(&settings, &sdr, &hdr, &output, &params, &mut cb)
                    };
                    match &res {
                        Ok(()) => logs.push(format!("✅ 完成：{}", output.display())),
                        Err(e) => logs.push(format!("❌ 失败：{}", e)),
                    }
                    outcomes.push((i, res));
                }
                (logs, outcomes)
            }).await;
            let _ = this.update(cx, |this, cx| {
                let (logs, outcomes) = result;
                this.gm_log = logs;
                let mut ok = 0usize;
                let mut failed = 0usize;
                let done_label = this.t("完成", "Done").to_string();
                let cancel_label = this.t("已取消", "Cancelled").to_string();
                for (i, res) in outcomes {
                    if let Some(pair) = this.gm_pairs.get_mut(i) {
                        match res {
                            Ok(()) => { pair.state = JobState::Done; pair.progress = 100.0; pair.message = done_label.clone(); ok += 1; }
                            Err(e) if e.contains("已取消") => { pair.state = JobState::Cancelled; pair.message = cancel_label.clone(); }
                            Err(e) => { pair.state = JobState::Failed; pair.message = e; failed += 1; }
                        }
                    }
                }
                this.gm_running = false;
                this.gm_cancel = None;
                if failed == 0 && ok > 0 {
                    this.set_status(StatusKind::Success, format!("{} {ok} {}", this.t("GainMap 合成完成：", "GainMap compose finished:"), this.t("个配对", "pairs")));
                } else if failed > 0 {
                    this.set_status(StatusKind::Error, format!("{} {failed} {}", this.t("GainMap 合成失败：", "GainMap compose failed:"), this.t("个配对，详见日志", "pair(s), see log")));
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    pub fn gainmap_page(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let header = row().flex_shrink_0().px(px(22.)).pt(px(16.)).pb(px(12.)).gap(px(8.))
            .child(section_title(if zh { "GainMap 合成" } else { "GainMap compose" },
                if zh { "SDR 底图 + HDR 参考图 → 带增益图的 Ultra HDR 文件（原版配对 / 队列 / 日志布局）" } else { "SDR base + HDR reference → Ultra HDR file (original pair / queue / log layout)" }, p))
            .child(div().flex_1())
            .child(self.btn("gm-back", self.t("返回工作台", "Back to workbench"), BtnKind::Ghost, true, cx, |s, _, cx| { s.page = Page::Workbench; cx.notify(); }))
            .child(self.btn("gm-start", self.t("开始合成", "Start compose"), BtnKind::Primary, !self.gm_pairs.is_empty() && !self.gm_running, cx, |s, _, cx| s.gm_start(cx)))
            .child(self.btn("gm-stop", self.t("停止", "Stop"), BtnKind::Danger, self.gm_running, cx, |s, _, cx| { if let Some(c) = &s.gm_cancel { c.store(true, Ordering::Relaxed); } s.set_status(StatusKind::Warning, s.t("正在停止…", "Stopping…")); cx.notify(); }));

        // left options
        let base_q = self.gm_base_quality as i32;
        let gain_q = self.gm_gain_quality as i32;
        let bd_hint = format!("{} → distance {:.1}", base_q, ((100 - base_q) as f64 * 25.0 / 1000.0 * 10.0).round());
        let gd_hint = format!("{}%", gain_q);
        let options = col().gap(px(12.)).p(px(16.)).pb(px(24.))
            .child(bold(self.t("合成参数", "Compose parameters"), p.sub, 12.))
            .child(self.field_with_label(self.t("输出格式", "Output format"), self.select_field("gm-sel-format", if zh { ["JPEG · Ultra HDR", "AVIF · tmap", "JXL · jhgm"][match self.gm_format.as_str() { "avif" => 1, "jxl" => 2, _ => 0 }] } else { ["JPEG · Ultra HDR", "AVIF · tmap", "JXL · jhgm"][match self.gm_format.as_str() { "avif" => 1, "jxl" => 2, _ => 0 }] }, "gm_format", self.gm_format.clone(), cx), p))
            .child(self.field_with_label(self.t("GainMap 编码器", "GainMap encoder"), self.select_field("gm-sel-encoder", self.gm_encoder.clone(), "gm_encoder", self.gm_encoder.clone(), cx), p))
            .child(hint(if zh { "JPEG 可选 cjpegli / FFmpeg mjpeg；AVIF 可选 libaom-av1 / libsvtav1。JXL 的 jhgm 由 libjxl 承载。" } else { "JPEG: cjpegli or FFmpeg mjpeg; AVIF: libaom-av1 or libsvtav1." }, p))
            .child(self.field_with_label(self.t("元数据承载", "Metadata carrier"), self.select_field("gm-sel-metadata", match self.gm_metadata.as_str() { "xmp" => "XMP hdrgm", "both" => "ISO + XMP", _ => "ISO 21496-1" }, "gm_metadata", self.gm_metadata.clone(), cx), p))
            .child(hint(if zh { "JPEG 支持 ISO / XMP / 两者；AVIF 的 tmap 只承载 ISO。" } else { "JPEG supports ISO / XMP / both; AVIF tmap is ISO only." }, p))
            .child(col().gap(px(5.)).child(text(self.t("底图质量", "Base quality"), p.sub, 11.5))
                .child(row().gap(px(8.)).items_center().child(self.num_box("gm_base_quality", 74., "%", p)).child(bold(bd_hint, p.accent, 11.5))))
            .child(col().gap(px(5.)).child(text(self.t("增益图质量", "Gain map quality"), p.sub, 11.5))
                .child(row().gap(px(8.)).items_center().child(self.num_box("gm_gain_quality", 74., "%", p)).child(bold(gd_hint, p.accent, 11.5))))
            .child(col().gap(px(5.)).child(text(self.t("HDR 峰值亮度（留空 = auto）", "HDR peak nits (empty = auto)"), p.sub, 11.5))
                .child(row().gap(px(8.)).items_center().child(self.num_box("gm_peak_nits", 110., "nit", p)).child(micro(if zh { "优先读静态元数据，缺失时按内容" } else { "Static metadata first, then content" }, p))))
            .child(self.field_with_label(self.t("底图色域", "Base gamut"), self.select_field("gm-sel-gamut", if self.gm_base_gamut == "bt2020" { "Rec.2020 (SDR)" } else { "sRGB (SDR)" }, "gm_base_gamut", self.gm_base_gamut.clone(), cx), p))
            .child(self.toggle_row("gm-mc", self.t("RGB 多通道增益图", "RGB multichannel gain map"), self.t("关闭 = 单通道灰度，体积更小", "Off = grayscale, smaller"), self.gm_multichannel, cx, |s, _, cx| s.toggle_option("gm_multichannel", cx)))
            .child(self.field_with_label(self.t("增益图分辨率", "Gain map resolution"), self.select_field("gm-sel-down", format!("1/{} 分辨率", self.gm_downsample), "gm_downsample", self.gm_downsample.to_string(), cx), p));
        let left = card(p).w(px(326.)).flex_shrink_0().h_full()
            .child(self.scroll_area("gm-left-scroll", &self.preset_detail_scroll, options));

        // right: slots + queue + log
        let slot = |title: &'static str, file: &Option<PathBuf>, sdr: bool, p: Palette, cx: &mut Context<Self>| -> Div {
            let (name, info) = match file {
                Some(path) => (path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), path.to_string_lossy().to_string()),
                None => (self.t("尚未选择", "No file selected").to_string(), String::new()),
            };
            card(p).flex_1().min_w_0().p(px(12.)).gap(px(7.))
                .child(row().child(bold(title, p.text, 12.)).child(div().flex_1()).child(self.btn_s(SharedString::from(if sdr { "gm-pick-sdr" } else { "gm-pick-hdr" }), self.t("选择", "Pick"), BtnKind::Secondary, true, cx, move |s, w, cx| s.gm_pick(sdr, w, cx))))
                .child(div().min_h(px(34.)).flex().items_center().child(if file.is_some() { text(name, p.text, 12.5) } else { hint(self.t("拖入文件，或点击「选择」", "Drop a file or click Pick"), p) }))
                .child(div().min_w_0().truncate().text_size(px(10.5)).text_color(rgb(p.faint)).child(info))
        };
        let slots = card(p).p(px(14.)).gap(px(10.))
            .child(row().gap(px(8.)).child(div().w(px(3.)).h(px(14.)).rounded(px(1.5)).bg(rgb(p.accent))).child(bold(self.t("当前配对", "Current pair"), p.text, 13.5)).child(micro(self.t("左：SDR 底图 → 右：HDR 参考图", "Left: SDR base → right: HDR reference"), p)))
            .child(row().gap(px(10.)).items_center()
                .child(slot(if zh { "SDR 底图" } else { "SDR base" }, &self.gm_sdr, true, p, cx))
                .child(text("→", p.faint, 18.))
                .child(slot(if zh { "HDR 参考图" } else { "HDR reference" }, &self.gm_hdr, false, p, cx)))
            .child(row().gap(px(8.)).justify_end()
                .child(self.btn_s("gm-pair-clear", self.t("清除配对", "Clear pair"), BtnKind::Ghost, self.gm_sdr.is_some() || self.gm_hdr.is_some(), cx, |s, _, cx| { s.gm_sdr = None; s.gm_hdr = None; cx.notify(); }))
                .child(self.btn_s("gm-pair-add", self.t("加入合成队列", "Add to queue"), BtnKind::Primary, self.gm_sdr.is_some() && self.gm_hdr.is_some(), cx, |s, _, cx| s.gm_add_pair(cx))));

        let mut pairs = col().gap(px(4.)).p(px(10.));
        if self.gm_pairs.is_empty() {
            pairs = pairs.child(div().py(px(26.)).flex().justify_center().child(hint(self.t("尚无配对。配对按 SDR 底图与 HDR 参考图的顺序加入，输出名称为 <底图名>_ultrahdr.<扩展名>", "No pairs yet. Output name is <base>_ultrahdr.<ext>"), p)));
        } else {
            for (i, pair) in self.gm_pairs.iter().enumerate() {
                let sdr_name = pair.sdr.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let hdr_name = pair.hdr.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                pairs = pairs.child(row().gap(px(10.)).h(px(34.)).px(px(8.)).rounded(px(7.)).hover(|s| s.bg(rgb(p.card_hi)))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(12.)).text_color(rgb(p.text)).child(sdr_name))
                    .child(micro("+", p)).child(div().flex_1().min_w_0().truncate().text_size(px(12.)).text_color(rgb(p.text)).child(hdr_name))
                    .child(badge(pair.state.label(zh), p.sub, p.chip))
                    .child(div().id(SharedString::from(format!("gm-del-{i}"))).w(px(20.)).cursor_pointer().text_color(rgb(p.faint)).hover(|s| s.text_color(rgb(p.danger))).child("×")
                        .on_click(cx.listener(move |this, _, _, cx| { if i < this.gm_pairs.len() && !this.gm_running { this.gm_pairs.remove(i); cx.notify(); } }))));
            }
        }
        let pair_queue = card(p).flex_1().min_h_0()
            .child(row().flex_shrink_0().px(px(14.)).h(px(40.)).gap(px(8.)).border_b_1().border_color(rgb(p.border))
                .child(bold(self.t("配对队列", "Pair queue"), p.text, 13.)).child(micro(format!("{} {}", self.gm_pairs.len(), self.t("个配对", "pairs")), p))
                .child(div().flex_1())
                .child(self.btn_s("gm-clear", self.t("清空队列", "Clear queue"), BtnKind::Ghost, !self.gm_pairs.is_empty() && !self.gm_running, cx, |s, _, cx| { if !s.gm_running { s.gm_pairs.clear(); cx.notify(); } })))
            .child(self.scroll_area("gm-queue-scroll", &self.preset_scroll, pairs));

        let mut log_col = col().gap(px(1.)).p(px(10.));
        if self.gm_log.is_empty() {
            log_col = log_col.child(hint(self.t("日志会显示在配对、校验与编码过程中。", "Log output appears here."), p));
        } else {
            for line in &self.gm_log {
                let color = if line.contains('❌') { p.danger } else if line.contains('⚠') { p.warn } else { p.sub };
                log_col = log_col.child(text(line.clone(), color, 11.).font_family("Cascadia Mono").line_height(px(17.)));
            }
        }
        let log_card = card(p).h(px(190.)).flex_shrink_0()
            .child(row().flex_shrink_0().px(px(14.)).h(px(36.)).gap(px(8.)).border_b_1().border_color(rgb(p.border)).child(bold(self.t("合成日志", "Compose log"), p.text, 12.5)))
            .child(div().id("gm-log-scroll").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().child(log_col));

        col().size_full().child(header)
            .child(div().flex().flex_row().flex_1().min_h_0().gap(px(14.)).px(px(22.)).pb(px(16.))
                .child(left)
                .child(col().flex_1().min_w_0().min_h_0().gap(px(12.))
                    .child(slots).child(pair_queue).child(log_card)))
    }
}
