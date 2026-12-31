use super::widgets::*;
use super::*;

impl PictureUi {
    pub fn confirm_save_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.input_value("preset_name", cx).trim().to_string();
        if name.is_empty() {
            self.preset_name_error = self.t("请输入预设名称", "Enter a preset name").into();
            cx.notify();
            return;
        }
        let safe: String = name.chars().map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
        let dir = Settings::presets_dir();
        if let Err(e) = fs::create_dir_all(&dir) { self.preset_name_error = format!("无法创建预设目录：{e}"); cx.notify(); return; }
        let path = dir.join(format!("{safe}.json"));
        let data = PresetData::from(&self.options);
        match serde_json::to_string_pretty(&data).map_err(|e| e.to_string()).and_then(|text| fs::write(&path, text).map_err(|e| e.to_string())) {
            Ok(()) => {
                self.preset_entries = load_presets();
                self.preset_selected = self.preset_entries.iter().position(|p| p.path.as_ref() == Some(&path)).or(Some(self.preset_entries.len() - 1));
                self.settings.selected_preset = name.clone();
                self.modal = None;
                self.preset_name_error.clear();
                self.set_input("preset_name", String::new(), window, cx);
                self.set_status(StatusKind::Success, format!("已保存预设「{name}」"));
            }
            Err(e) => { self.preset_name_error = format!("保存失败：{e}"); }
        }
        cx.notify();
    }

    pub fn apply_preset(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.preset_entries.get(idx) else { return };
        let name = entry.name.clone();
        let data = entry.data.clone();
        data.apply_to(&mut self.options);
        if let Some(c) = data.concurrency { self.settings.concurrency = c.clamp(1, 128) as u32; self.set_input("concurrency", self.settings.concurrency.to_string(), window, cx); }
        if self.options.format == "jpg" && self.options.jpeg_encoder != "EntropyOnly" { self.options.encoder_backend = if self.options.jpeg_encoder == "Cjpegli" { "Cjpegli".into() } else { "Ffmpeg".into() }; }
        self.options.sync_backend();
        self.refresh_option_inputs(window, cx);
        self.settings.selected_preset = name.clone();
        self.set_status(StatusKind::Success, format!("已应用预设「{name}」到当前参数；待处理任务已同步"));
        self.after_option_change(cx);
    }

    pub fn refresh_option_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let o = self.options.clone();
        self.quality_slider.update(cx, |state, cx| state.set_value(o.quality.clamp(0, 100) as f32, window, cx));
        let pairs: Vec<(&'static str, String)> = vec![
            ("quality", o.quality.to_string()), ("max_dimension", o.max_dimension.to_string()),
            ("anim_fps", o.anim_fps.map(|v| v.to_string()).unwrap_or_default()),
            ("anim_loop", o.anim_loop.to_string()), ("anim_scale_w", o.anim_scale_w.to_string()),
            ("anim_duration", o.anim_duration.map(|v| v.to_string()).unwrap_or_default()),
            ("png_dpi", o.png_dpi.to_string()), ("thumbnail_size", o.thumbnail_size.to_string()),
            ("thumbnail_quality", o.thumbnail_quality.to_string()), ("avif_cpu_used", o.avif_cpu_used.to_string()),
            ("avif_svt_preset", o.avif_svt_preset.to_string()), ("avif_denoise", o.avif_denoise.to_string()),
            ("avif_nvenc_aq", o.avif_nvenc_aq.to_string()), ("avif_hw_level", o.avif_hw_level.to_string()),
            ("webp_compression", o.webp_compression.to_string()), ("jxl_effort", o.jxl_effort.to_string()),
            ("cjxl_effort", o.cjxl_effort.to_string()), ("cjxl_photon_iso", o.cjxl_photon_iso.to_string()),
            ("cjpegli_psnr", format!("{:.1}", o.cjpegli_psnr)), ("tiff_dpi", o.tiff_dpi.to_string()),
            ("dng_jxl_quality", o.dng_jxl_quality.to_string()), ("dng_jxl_effort", o.dng_jxl_effort.to_string()),
            ("dng_jxl_decode_speed", o.dng_jxl_decode_speed.to_string()), ("gainmap_quality", o.gainmap_quality.to_string()),
            ("gainmap_nits", o.gainmap_nits.to_string()), ("threads", o.threads.to_string()),
        ];
        for (k, v) in pairs { self.set_input(k, v, window, cx); }
    }

    pub fn import_preset_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dialog = rfd::AsyncFileDialog::new().set_title(self.t("导入预设 JSON", "Import preset JSON")).add_filter("JSON", &["json"]);
        dialogs::file(dialog, window, cx, |this, path, _, cx| this.import_preset_from(&path, cx));
    }

    pub fn import_preset_from(&mut self, path: &Path, cx: &mut Context<Self>) {
        let bytes = match fs::read(path) { Ok(b) => b, Err(e) => { self.set_status(StatusKind::Error, format!("无法读取预设：{e}")); cx.notify(); return; } };
        let data: PresetData = match serde_json::from_slice::<PresetData>(&bytes) {
            Ok(d) => d,
            Err(e) => { self.set_status(StatusKind::Error, format!("预设 JSON 无法解析：{e}")); cx.notify(); return; }
        };
        let original_name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "导入预设".into());
        let safe: String = original_name.chars().map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
        let dir = Settings::presets_dir();
        if let Err(e) = fs::create_dir_all(&dir) { self.set_status(StatusKind::Error, format!("无法创建预设目录：{e}")); cx.notify(); return; }
        let mut target = dir.join(format!("{safe}.json"));
        let mut name = safe.clone();
        let mut n = 2;
        while target.exists() && self.preset_entries.iter().any(|p| p.path.as_ref() == Some(&target)) {
            name = format!("{safe} ({n})"); target = dir.join(format!("{name}.json")); n += 1;
        }
        match fs::write(&target, serde_json::to_string_pretty(&data).unwrap_or_else(|_| "{}".into())) {
            Ok(()) => {
                self.preset_entries = load_presets();
                self.preset_selected = self.preset_entries.iter().position(|p| p.path.as_ref() == Some(&target));
                self.preset_source_filter = 2;
                self.set_status(StatusKind::Success, format!("已导入预设「{name}」"));
            }
            Err(e) => self.set_status(StatusKind::Error, format!("导入预设失败：{e}")),
        }
        cx.notify();
    }

    pub fn export_selected_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(idx) = self.preset_selected else { return };
        let Some(entry) = self.preset_entries.get(idx) else { return };
        let name = entry.name.clone();
        let text = serde_json::to_string_pretty(&entry.data).unwrap_or_default();
        let file_name: String = name.chars().map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect::<String>() + ".json";
        let dialog = rfd::AsyncFileDialog::new().set_title(self.t("导出预设 JSON", "Export preset JSON")).set_file_name(&file_name).add_filter("JSON", &["json"]);
        dialogs::save(dialog, window, cx, move |this, path, _, _| {
            match fs::write(&path, &text) {
                Ok(()) => this.set_status(StatusKind::Success, format!("已导出预设到 {}", path.display())),
                Err(e) => this.set_status(StatusKind::Error, format!("导出失败：{e}")),
            }
        });
    }

    pub fn delete_selected_preset(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.preset_selected else { return };
        let Some(entry) = self.preset_entries.get(idx) else { return };
        let Some(path) = entry.path.clone() else { return };
        let name = entry.name.clone();
        match fs::remove_file(&path) {
            Ok(()) => {
                self.preset_entries = load_presets();
                self.preset_selected = if self.preset_entries.is_empty() { None } else { Some(idx.min(self.preset_entries.len() - 1)) };
                self.set_status(StatusKind::Success, format!("已删除用户预设「{name}」"));
            }
            Err(e) => self.set_status(StatusKind::Error, format!("删除失败：{e}")),
        }
        cx.notify();
    }

    pub fn presets_page(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let search = self.input_value("preset_search", cx).to_lowercase();
        let visible: Vec<usize> = self.preset_entries.iter().enumerate().filter(|(_, e)| {
            let src_ok = match self.preset_source_filter { 1 => e.source == "内置", 2 => e.source != "内置", _ => true };
            let text = format!("{} {} {}", e.name, e.source, model::preset_summary(&e.data)).to_lowercase();
            src_ok && (search.is_empty() || text.contains(&search))
        }).map(|(i, _)| i).collect();
        let n_builtin = self.preset_entries.iter().filter(|e| e.source == "内置").count();
        let n_user = self.preset_entries.len() - n_builtin;

        let header = row().flex_shrink_0().px(px(22.)).pt(px(16.)).pb(px(12.)).gap(px(8.))
            .child(section_title(if zh { "预设库" } else { "Preset library" },
                format!("{} · {} {}", if zh { "原版 29 个内置预设 + 用户预设，支持导入 / 导出原版 JSON 格式" } else { "The original 29 built-in presets + user presets; imports original PascalCase JSON" }, n_builtin, if zh { "内置" } else { "built-in" }), p))
            .child(div().flex_1())
            .child(self.btn("preset-save-current", format!("＋ {}", self.t("保存当前为预设", "Save current as preset")), BtnKind::Primary, true, cx, |s, _, cx| { s.preset_name_error.clear(); s.modal = Some(Modal::SavePreset); cx.notify(); }))
            .child(self.btn("preset-import", self.t("导入预设…", "Import preset…"), BtnKind::Secondary, true, cx, |s, w, cx| s.import_preset_dialog(w, cx)));

        // left: filters + search + list
        let mut filters = row().gap(px(4.));
        for (i, lzh, len, count) in [(0usize, "全部", "All", self.preset_entries.len()), (1, "内置", "Built-in", n_builtin), (2, "用户", "User", n_user)] {
            let active = self.preset_source_filter == i;
            filters = filters.child(
                div().id(SharedString::from(format!("pfilter-{i}"))).h(px(26.)).px(px(10.)).flex().items_center().rounded(px(7.)).cursor_pointer().text_size(px(11.5))
                    .when(active, |d| d.bg(rgb(p.accent)).text_color(rgb(p.on_accent)))
                    .when(!active, |d| d.bg(rgb(p.field)).text_color(rgb(p.sub)).border_1().border_color(rgb(p.border)).hover(|s| s.text_color(rgb(p.text))))
                    .child(format!("{} {count}", if zh { lzh } else { len }))
                    .on_click(cx.listener(move |this, _, _, cx| { this.preset_source_filter = i; cx.notify(); })),
            );
        }
        let mut list = col().gap(px(4.)).p(px(8.));
        if visible.is_empty() {
            list = list.child(div().py(px(36.)).flex().justify_center().child(hint(self.t("没有匹配的预设", "No matching presets"), p)));
        }
        for &idx in &visible {
            let entry = &self.preset_entries[idx];
            let selected = self.preset_selected == Some(idx);
            let builtin = entry.source == "内置";
            list = list.child(
                div().id(SharedString::from(format!("preset-row-{idx}"))).flex().flex_row().items_center().gap(px(10.)).px(px(11.)).py(px(9.)).rounded(px(9.)).cursor_pointer()
                    .border_1().when(selected, |d| d.bg(rgb(p.selection)).border_color(rgb(p.accent))).when(!selected, |d| d.border_color(rgb(p.card)).hover(|s| s.bg(rgb(p.card_hi))))
                    .child(div().w(px(30.)).h(px(30.)).flex_shrink_0().flex().items_center().justify_center().rounded(px(8.)).bg(rgb(p.card_hi)).text_color(rgb(if builtin { p.accent } else { p.warn })).text_size(px(14.)).child(preset_icon(&entry.name)))
                    .child(col().flex_1().min_w_0().gap(px(1.))
                        .child(row().gap(px(6.)).child(div().min_w_0().truncate().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(if selected { p.text } else { p.text })).child(entry.name.clone()))
                            .child(badge(if builtin { if zh { "内置" } else { "Built-in" } } else { if zh { "用户" } else { "User" } }, if builtin { p.accent } else { p.warn }, p.card_hi)))
                        .child(div().min_w_0().truncate().text_size(px(11.)).text_color(rgb(p.sub)).child(model::preset_summary(&entry.data))))
                    .on_click(cx.listener(move |this, _, _, cx| { this.preset_selected = Some(idx); cx.notify(); })),
            );
        }
        let left = card(p).w(px(430.)).flex_shrink_0().h_full()
            .child(col().gap(px(8.)).p(px(12.)).flex_shrink_0().border_b_1().border_color(rgb(p.border))
                .child(row().gap(px(8.)).child(filters).child(div().flex_1()).child(micro(format!("{} 项", visible.len()), p)))
                .child(self.field_surface(&self.inputs["preset_search"], cx)))
            .child(self.scroll_area("preset-list-scroll", &self.preset_scroll, list));

        // right: details
        let right = if let Some(idx) = self.preset_selected.and_then(|i| self.preset_entries.get(i).map(|e| (i, e))) {
            let (idx, entry) = idx;
            let builtin = entry.source == "内置";
            let details = preset_details(&entry.data, zh);
            let mut rows = col().gap(px(0.));
            for (k, v) in details {
                rows = rows.child(
                    row().items_start().gap(px(12.)).py(px(5.)).border_b_1().border_color(rgb(p.border))
                        .child(div().w(px(150.)).flex_shrink_0().text_size(px(11.5)).text_color(rgb(p.sub)).child(k))
                        .child(div().flex_1().min_w_0().text_size(px(11.5)).text_color(rgb(p.text)).child(v)),
                );
            }
            card(p).flex_1().min_w_0().h_full()
                .child(col().gap(px(4.)).p(px(18.)).flex_shrink_0().border_b_1().border_color(rgb(p.border))
                    .child(row().gap(px(8.))
                        .child(div().flex_1().min_w_0().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(p.text)).child(entry.name.clone()))
                        .child(badge(if builtin { if zh { "内置预设" } else { "Built-in preset" } } else { if zh { "用户预设" } else { "User preset" } }, if builtin { p.accent } else { p.warn }, if builtin { p.accent_soft } else { p.card_hi })))
                    .child(text(model::preset_summary(&entry.data), p.sub, 12.))
                    .child(row().flex_wrap().gap(px(7.)).mt(px(8.))
                        .child(self.btn("preset-apply", self.t("应用预设", "Apply preset"), BtnKind::Primary, true, cx, move |s, w, cx| s.apply_preset(idx, w, cx)))
                        .child(self.btn("preset-export", self.t("导出 JSON", "Export JSON"), BtnKind::Secondary, true, cx, |s, w, cx| s.export_selected_preset(w, cx)))
                        .child(self.btn("preset-delete", self.t("删除用户预设", "Delete user preset"), BtnKind::Ghost, !builtin, cx, |s, _, cx| s.delete_selected_preset(cx)))
                        .child(self.btn("preset-edit-params", self.t("查看 / 编辑当前参数", "Edit current parameters"), BtnKind::Ghost, true, cx, |s, _, cx| { s.page = Page::Parameters; s.param_tab = 0; cx.notify(); }))))
                .child(self.scroll_area("preset-detail-scroll", &self.preset_detail_scroll, col().p(px(18.)).child(rows)))
        } else {
            card(p).flex_1().min_w_0().h_full().child(div().flex().flex_1().items_center().justify_center().child(hint(self.t("从左侧选择一个预设查看详情", "Select a preset on the left"), p)))
        };
        col().size_full().child(header)
            .child(div().flex().flex_row().flex_1().min_h_0().gap(px(14.)).px(px(22.)).pb(px(16.)).child(left).child(right))
    }
}

pub fn preset_icon(name: &str) -> &'static str {
    for (prefix, glyph) in [
        ("📸", "📸"), ("🚀", "🚀"), ("✨", "✨"), ("🌐", "🌐"), ("🖼", "🖼"),
        ("🌅", "🌅"), ("🎬", "🎬"), ("🖨", "🖨"), ("⚡", "⚡"),
    ] {
        if name.starts_with(prefix) { return glyph; }
    }
    "✦"
}

pub fn preset_details(p: &PresetData, zh: bool) -> Vec<(&'static str, String)> {
    let mut v: Vec<(&'static str, String)> = vec![];
    let mut add = |k: &'static str, val: Option<String>| { if let Some(s) = val { if !s.is_empty() { v.push((k, s)); } } };
    add(if zh { "输出格式" } else { "Format" }, p.format.clone());
    add(if zh { "质量滑块" } else { "Quality" }, p.quality.map(|q| format!("{q}%")));
    add(if zh { "编码器后端" } else { "Encoder backend" }, p.encoder_backend.clone());
    add(if zh { "FFmpeg 编码器" } else { "FFmpeg encoder" }, p.encoder_name.clone());
    add(if zh { "JPEG 编码器" } else { "JPEG encoder" }, p.jpeg_encoder.clone());
    add(if zh { "色度子采样" } else { "Chroma" }, p.chroma.clone());
    add(if zh { "位深" } else { "Bit depth" }, p.bit_depth.clone());
    add(if zh { "无损" } else { "Lossless" }, p.lossless.map(|b| if b { if zh { "是" } else { "Yes" }.into() } else { if zh { "否" } else { "No" }.into() }));
    add(if zh { "色彩空间" } else { "Color space" }, p.color_space.clone());
    add(if zh { "色彩策略" } else { "Color strategy" }, p.color_strategy.clone());
    add(if zh { "色彩引擎" } else { "Color engine" }, p.color_engine.clone());
    add(if zh { "色调映射" } else { "Tone map" }, p.color_tone_map.clone());
    add(if zh { "元数据模式" } else { "Metadata" }, p.metadata_mode.clone());
    add(if zh { "PNG 预测" } else { "PNG prediction" }, p.png_pred.clone());
    add(if zh { "PNG 优化器" } else { "PNG optimizer" }, p.png_optimizer.clone());
    add(if zh { "PNG DPI" } else { "PNG DPI" }, p.png_dpi.filter(|d| *d > 0).map(|d| d.to_string()));
    add(if zh { "JPEG Huffman" } else { "JPEG Huffman" }, p.jpeg_huffman.clone());
    add(if zh { "JPEG DCT" } else { "JPEG DCT" }, p.jpeg_dct.clone());
    add(if zh { "JPEG 渐进档" } else { "JPEG progressive" }, p.jpeg_progressive_id.map(|v| v.to_string()));
    add(if zh { "JPEG LI 色度" } else { "JPEG LI chroma" }, p.cjpegli_chroma_subsampling.clone());
    add(if zh { "JPEG LI 渐进" } else { "JPEG LI progressive" }, p.cjpegli_progressive_id.map(|v| v.to_string()));
    add(if zh { "JPEG LI 优化 Huffman" } else { "JPEG LI optimize" }, p.cjpegli_optimize.map(|b| b.to_string()));
    add(if zh { "WebP 预设" } else { "WebP preset" }, p.webp_preset.clone());
    add(if zh { "WebP 无损压缩级别" } else { "WebP compression level" }, p.webp_compression_level.map(|v| v.to_string()));
    add("libaom cpu-used", p.avif_cpu_used.map(|v| v.to_string()));
    add("libaom tune", p.avif_tune.clone());
    add("libaom AQ mode", p.avif_aq_mode.clone());
    add("libaom CDEF", p.avif_enable_cdef.map(|b| b.to_string()));
    add("libaom IntraBC", p.avif_enable_intrabc.map(|b| b.to_string()));
    add("libaom denoise", p.avif_denoise_level.map(|v| v.to_string()));
    add("SVT preset", p.avif_svt_preset.map(|v| v.to_string()));
    add("SVT tune", p.avif_svt_tune.clone());
    add(if zh { "硬件预设级别" } else { "HW preset level" }, p.avif_hw_preset_level.map(|v| v.to_string()));
    add(if zh { "NVENC AQ 强度" } else { "NVENC AQ strength" }, p.avif_nvenc_aq_strength.map(|v| v.to_string()));
    add("NVENC spatial AQ", p.avif_nvenc_spatial_aq.map(|b| b.to_string()));
    add(if zh { "低功耗模式" } else { "Low power" }, p.avif_low_power.map(|b| b.to_string()));
    add(if zh { "JXL effort" } else { "JXL effort" }, p.jxl_effort.map(|v| v.to_string()));
    add(if zh { "JXL modular" } else { "JXL modular" }, p.jxl_modular.map(|b| b.to_string()));
    add(if zh { "JXL 渐进" } else { "JXL progressive" }, p.cjxl_progressive.map(|b| b.to_string()));
    add(if zh { "JXL 光子噪声 ISO" } else { "JXL photon noise ISO" }, p.cjxl_photon_noise_iso.filter(|v| *v > 0).map(|v| v.to_string()));
    add(if zh { "JXL 无损重封装 JPEG" } else { "JXL lossless JPEG" }, p.jxl_lossless_jpeg.map(|b| b.to_string()));
    add(if zh { "TIFF 压缩" } else { "TIFF compression" }, p.tiff_compression_algo.clone());
    add(if zh { "TIFF DPI" } else { "TIFF DPI" }, p.tiff_dpi.filter(|d| *d > 0).map(|d| d.to_string()));
    add(if zh { "GIF 调色板优化" } else { "GIF palette" }, p.gif_palette_optimize.map(|b| b.to_string()));
    add(if zh { "GIF 抖动" } else { "GIF dither" }, p.gif_dither.map(|b| b.to_string()));
    add(if zh { "动图帧率" } else { "Animation FPS" }, p.animation_fps.map(|v| v.to_string()));
    add(if zh { "循环次数" } else { "Loop" }, p.animation_loop.map(|v| v.to_string()));
    add(if zh { "缩放宽度" } else { "Scale width" }, p.animation_scale_w.filter(|v| *v > 0).map(|v| v.to_string()));
    add(if zh { "最大时长" } else { "Max duration" }, p.animation_duration.filter(|v| *v > 0.0).map(|v| format!("{v} s")));
    add(if zh { "自动线程" } else { "Auto threads" }, p.auto_threads.map(|b| b.to_string()));
    add(if zh { "手动线程数" } else { "Manual threads" }, p.manual_threads.map(|v| v.to_string()));
    add(if zh { "最长边限制" } else { "Max dimension" }, p.enable_max_dimension.map(|b| b.to_string()));
    add(if zh { "最长边像素" } else { "Max dimension px" }, p.max_dimension.map(|v| v.to_string()));
    add(if zh { "剥离 GPS" } else { "Strip GPS" }, p.strip_exif_gps.map(|b| b.to_string()));
    add(if zh { "剥离时间" } else { "Strip dates" }, p.strip_exif_time.map(|b| b.to_string()));
    add(if zh { "剥离相机信息" } else { "Strip camera" }, p.strip_exif_camera.map(|b| b.to_string()));
    add(if zh { "剥离全部 EXIF" } else { "Strip all EXIF" }, p.strip_exif_all.map(|b| b.to_string()));
    add(if zh { "剥离 XMP" } else { "Strip XMP" }, p.strip_xmp.map(|b| b.to_string()));
    add(if zh { "嵌入缩略图" } else { "Thumbnail" }, p.enable_thumbnail.map(|b| b.to_string()));
    add(if zh { "GainMap" } else { "GainMap" }, p.jpeg_gain_map.map(|b| b.to_string()));
    add(if zh { "GainMap 目标亮度" } else { "GainMap target nits" }, p.jpeg_gain_map_target_nits.map(|v| v.to_string()));
    add(if zh { "DNG 压缩" } else { "DNG compression" }, p.dng_compression.map(|v| v.to_string()));
    add(if zh { "JSON 导出" } else { "Export" }, Some(if zh { "PascalCase 原版格式，可导入原版或本应用" } else { "Original PascalCase JSON, importable by both apps" }.into()));
    v
}
