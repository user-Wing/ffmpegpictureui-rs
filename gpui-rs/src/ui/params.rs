use super::widgets::*;
use super::*;
use gpui_component::slider::Slider;

pub const PARAM_TABS: &[&str] = &["输出与质量", "编码器", "高级功能", "色彩管理", "元数据与隐私", "尺寸与动图", "RAW / DNG", "性能"];

impl PictureUi {
    pub fn select_field(&self, id: impl Into<gpui::ElementId>, label: impl Into<SharedString>, kind: &'static str, value: impl Into<SharedString>, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = self.pal();
        div().id(id).flex().flex_row().items_center().gap(px(8.)).h(px(32.)).px(px(10.)).rounded(px(8.)).bg(rgb(p.field)).border_1().border_color(rgb(p.border)).cursor_pointer()
            .hover(|s| s.border_color(rgb(p.accent)))
            .child(div().flex_1().min_w_0().truncate().text_size(px(12.5)).text_color(rgb(p.text)).child(label.into()))
            .child(text("▾", p.sub, 11.))
            .on_click(cx.listener(move |this, _, _, cx| this.open_select(kind, cx)))
    }

    pub fn field_with_label(&self, title: &'static str, control: impl IntoElement, p: Palette) -> Div {
        col().gap(px(5.)).flex_1().min_w_0().child(text(title, p.sub, 11.5)).child(control)
    }

    pub fn toggle_row<F>(&self, id: &'static str, title: impl Into<SharedString>, desc: impl Into<SharedString>, on: bool, cx: &mut Context<Self>, action: F) -> Stateful<Div>
    where F: Fn(&mut Self, &mut Window, &mut Context<Self>) + Clone + 'static {
        let p = self.pal();
        let title: SharedString = title.into();
        let desc: SharedString = desc.into();
        div().id(id).flex().flex_row().items_center().gap(px(12.)).px(px(10.)).py(px(8.)).rounded(px(8.)).cursor_pointer()
            .hover(|s| s.bg(rgb(p.card_hi)))
            .child(col().flex_1().min_w_0().gap(px(1.)).child(text(title, if on { p.text } else { p.sub }, 12.5)).when(desc.len() > 0, |d| d.child(micro(desc, p))))
            .child(self.toggle_switch(SharedString::from(format!("sw-{id}")), on, cx, action.clone()))
            .on_click(cx.listener(move |this, _, window, cx| { action(this, window, cx); cx.notify(); }))
    }

    pub fn num_box(&self, key: &'static str, width: f32, suffix: &'static str, p: Palette) -> Div {
        row().w(px(width)).h(px(32.)).px(px(9.)).rounded(px(8.)).bg(rgb(p.field)).border_1().border_color(rgb(p.border)).gap(px(4.))
            .child(div().flex_1().min_w_0().child(Input::new(&self.inputs[key]).appearance(false).text_size(px(12.5))))
            .when(!suffix.is_empty(), |d| d.child(micro(suffix, p)))
    }

    pub fn panel_card(&self, title: &'static str, desc: &'static str) -> Div {
        let p = self.pal();
        let mut d = col().gap(px(12.)).
            child(div().flex().flex_row().items_center().gap(px(8.))
                .child(div().w(px(3.)).h(px(14.)).rounded(px(1.5)).bg(rgb(p.accent)))
                .child(bold(title, p.text, 14.))
                .when(!desc.is_empty(), |d| d.child(micro(desc, p))));
        d = d.child(divider(p));
        d
    }

    pub fn callout(&self, tone: StatusKind, msg: impl Into<SharedString>) -> Div {
        let p = self.pal();
        let c = match tone { StatusKind::Info => p.accent, StatusKind::Success => p.success, StatusKind::Warning => p.warn, StatusKind::Error => p.danger };
        div().flex().flex_row().items_start().gap(px(8.)).px(px(11.)).py(px(8.)).rounded(px(8.)).bg(rgb(p.card_hi)).border_1().border_color(rgb(p.border))
            .child(dot(c, 6.))
            .child(div().flex_1().min_w_0().text_size(px(11.5)).line_height(px(17.)).text_color(rgb(p.sub)).child(msg.into()))
    }

    pub fn scroll_area(&self, id: impl Into<gpui::ElementId>, handle: &ScrollHandle, content: impl IntoElement) -> Div {
        col().flex_1().min_h_0().relative()
            .child(div().id(id).size_full().track_scroll(handle).overflow_y_scroll().overflow_x_hidden().child(content))
            .child(Self::scroll_bar(handle))
    }

    pub fn params_page(&self, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let tabs: Vec<&'static str> = if zh { PARAM_TABS.to_vec() } else { vec!["Output", "Encoder", "Extras", "Color", "Metadata", "Size & Motion", "RAW / DNG", "Performance"] };
        let mut tab_row = row().gap(px(4.)).flex_wrap();
        for (i, name) in tabs.iter().enumerate() {
            let active = self.param_tab == i;
            tab_row = tab_row.child(
                div().id(SharedString::from(format!("ptab-{i}"))).px(px(13.)).h(px(32.)).flex().items_center().rounded(px(8.)).cursor_pointer().text_size(px(12.5))
                    .when(active, |d| d.bg(rgb(p.accent)).text_color(rgb(p.on_accent)).font_weight(FontWeight::SEMIBOLD))
                    .when(!active, |d| d.text_color(rgb(p.sub)).hover(|s| s.bg(rgb(p.card_hi)).text_color(rgb(p.text))))
                    .child(*name)
                    .on_click(cx.listener(move |this, _, _, cx| { this.param_tab = i; cx.notify(); })),
            );
        }
        let body: Div = match self.param_tab {
            0 => self.param_output(cx),
            1 => self.param_encoder(cx),
            2 => self.param_extras(cx),
            3 => self.param_color(cx),
            4 => self.param_metadata(cx),
            5 => self.param_motion(cx),
            6 => self.param_raw(cx),
            _ => self.param_performance(cx),
        };
        col().size_full().gap(px(12.)).px(px(22.)).pt(px(18.)).pb(px(0.))
            .child(row().gap(px(12.)).items_end()
                .child(section_title(if zh { "转换参数" } else { "Conversion parameters" }, if zh { "全部选项按用途分组；待处理任务会实时跟随当前参数" } else { "Grouped by purpose; pending jobs follow the current parameters live" }, p))
                .child(div().flex_1())
                .child(self.btn("param-copy-summary", if zh { "复制摘要" } else { "Copy summary" }, BtnKind::Ghost, true, cx, |s, _, cx| {
                    let txt = options_summary(&s.options);
                    cx.write_to_clipboard(ClipboardItem::new_string(txt));
                    s.set_status(StatusKind::Success, s.t("参数摘要已复制", "Parameter summary copied"));
                })))
            .child(tab_row)
            .child(self.scroll_area("param-scroll", &self.param_scroll, col().gap(px(14.)).pb(px(24.)).pr(px(12.)).max_w(px(1120.)).child(body)))
    }

    fn param_output(&self, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let o = &self.options;
        // mode segmented
        let mut modes = row().gap(px(6.));
        for (value, label_zh, label_en, hint_zh, hint_en) in [
            ("static", "静态图片", "Still image", "一张输入 → 一张静态图", "One input → one still image"),
            ("animation", "动图 / 视频", "Animation / video", "GIF / APNG / WebP / AVIF / JXL / WebM", "GIF / APNG / WebP / AVIF / JXL / WebM"),
            ("raw", "RAW 照片", "RAW photo", "相机 RAW / DNG → 任意格式", "Camera RAW / DNG → any format"),
        ] {
            let active = self.options.mode == value;
            modes = modes.child(
                div().id(SharedString::from(format!("mode-tile-{value}"))).flex().flex_col().gap(px(2.)).flex_1().min_w(px(160.)).px(px(12.)).py(px(10.)).rounded(px(10.)).cursor_pointer().border_1()
                    .when(active, |d| d.bg(rgb(p.accent_soft)).border_color(rgb(p.accent)))
                    .when(!active, |d| d.bg(rgb(p.field)).border_color(rgb(p.border)).hover(|s| s.border_color(rgb(p.border_hi))))
                    .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(if active { p.accent } else { p.text })).child(if zh { label_zh } else { label_en }))
                    .child(micro(if zh { hint_zh } else { hint_en }, p))
                    .on_click(cx.listener(move |this, _, window, cx| { this.choose("mode", value, window, cx); })),
            );
        }
        // format tiles
        let mut formats = row().flex_wrap().gap(px(8.));
        for &(value, label, hint) in model::FORMATS {
            if o.mode == "raw" && !matches!(value, "dng" | "tiff" | "jpg" | "png" | "avif" | "jxl" | "bmp") { continue; }
            if o.mode != "animation" && value == "webm" { continue; }
            let active = o.format == value;
            formats = formats.child(
                div().id(SharedString::from(format!("fmt-tile-{value}"))).flex().flex_col().gap(px(1.)).w(px(122.)).px(px(11.)).py(px(8.)).rounded(px(9.)).cursor_pointer().border_1()
                    .when(active, |d| d.bg(rgb(p.accent_soft)).border_color(rgb(p.accent)))
                    .when(!active, |d| d.bg(rgb(p.field)).border_color(rgb(p.border)).hover(|s| s.border_color(rgb(p.border_hi)).bg(rgb(p.card_hi))))
                    .child(div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(if active { p.accent } else { p.text })).child(label))
                    .child(micro(format!(".{}", engine::encode_ext(value)), p))
                    .when(value == o.format, |d| d)
                    .on_click(cx.listener(move |this, _, window, cx| { this.choose("format", value, window, cx); })),
            );
        }
        let lossless_locked = is_lossless_format(&o.format) || o.jpeg_encoder == "EntropyOnly";
        let quality_row = row().gap(px(12.)).items_center()
            .child(div().flex_1().min_w_0().h(px(24.)).flex().items_center().child(Slider::new(&self.quality_slider).disabled(lossless_locked)).when(lossless_locked, |d| d.opacity(0.4)))
            .child(self.num_box("quality", 70., "", p))
            .child(bold(o.quality_label(), p.accent, 12.));
        let three = row().gap(px(12.))
            .child(self.field_with_label(if zh { "色度子采样" } else { "Chroma subsampling" }, self.select_field("sel-chroma", o.chroma.clone(), "chroma", o.chroma.clone(), cx), p))
            .child(self.field_with_label(if zh { "位深" } else { "Bit depth" }, self.select_field("sel-bitdepth", if o.bit_depth == "auto" { "auto".into() } else { format!("{}-bit", o.bit_depth) }, "bit_depth", o.bit_depth.clone(), cx), p))
            .child(self.field_with_label(if zh { "输出矩阵" } else { "Output matrix" }, self.select_field("sel-outmatrix", o.color_out_matrix.clone(), "out_matrix", o.color_out_matrix.clone(), cx), p));
        card(p).p(px(16.)).gap(px(12.))
            .child(bold(if zh { "转换模式" } else { "Conversion mode" }, p.text, 14.))
            .child(modes)
            .child(bold(if zh { "输出格式" } else { "Output format" }, p.text, 14.))
            .child(formats)
            .child(divider(p))
            .child(row().gap(px(12.)).items_end()
                .child(self.field_with_label(if zh { "编码器" } else { "Encoder" }, self.select_field("sel-encoder-main", o.encoder_caption(), "encoder", o.encoder_caption(), cx), p)))
            .child(col().gap(px(6.))
                .child(row().child(text(if lossless_locked { if zh { "无损锁定 · 质量不可调" } else { "Lossless lock · quality fixed" } } else { if zh { "质量" } else { "Quality" } }, p.sub, 11.5)).when(!lossless_locked, |d| d))
                .child(quality_row)
                .when(lossless_locked, |d| d.child(hint(if o.jpeg_encoder == "EntropyOnly" { if zh { "仅熵编码优化不重新编码像素，质量由源 JPEG 决定。" } else { "Entropy-only mode keeps source DCT coefficients and quality." } } else { if zh { "PNG / APNG / TIFF 为无损格式，质量自动锁定。" } else { "PNG, APNG and TIFF are lossless; quality is locked." } }, p))))
            .child(three)
            .child(divider(p))
            .child(self.toggle_row("tg-lossless", if zh { "无损编码" } else { "Lossless encoding" }, if zh { "WebP / JXL / AVIF(libaom, SVT) 可用；JPEG mjpeg 与硬件编码不支持真无损" } else { "Available for WebP / JXL / AVIF software encoders; not for mjpeg or hardware encoders" }, o.lossless, cx, |s, _, cx| s.toggle_option("lossless", cx)))
    }

    fn param_encoder(&self, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let o = &self.options;
        let mut body = self.panel_card(if zh { "编码器专属选项" } else { "Encoder options" }, if zh { "仅显示当前格式与编码器真正会用到的参数" } else { "Only options that apply to the current format and encoder" });
        body = body.child(self.select_field("sel-encoder-tab", o.encoder_caption(), "encoder", o.encoder_caption(), cx));
        match o.format.as_str() {
            "jpg" => {
                if o.jpeg_encoder == "Cjpegli" {
                    body = body
                        .child(col().gap(px(4.)).child(bold("cjpegli · JPEG LI", p.text, 13.)).child(hint(if zh { "感知距离 (distance) 由质量滑块映射；启用 Huffman 优化时可使用渐进输出。" } else { "Quality maps to butteraugli distance; progressive output needs Huffman optimisation." }, p)))
                        .child(grid3(p,
                            self.field_with_label("色度子采样", self.select_field("sel-cjpegli-chroma", o.cjpegli_chroma.clone(), "cjpegli_chroma", o.cjpegli_chroma.clone(), cx), p),
                            self.field_with_label(if zh { "渐进档位" } else { "Progressive" }, self.select_field("sel-cjpegli-prog", "渐进档位", "cjpegli_prog", prog_label(o.cjpegli_progressive), cx), p),
                            self.field_with_label(if zh { "编码后端" } else { "Backend" }, self.select_field("sel-cjpegli-backend", "编码后端", "cjpegli_backend", o.cjpegli_backend.clone(), cx), p),
                        ))
                        .child(self.toggle_row("tg-cjpegli-opt", if zh { "优化 Huffman 编码" } else { "Optimise Huffman coding" }, if zh { "关闭时强制使用 --fixed_code 与 -p 0（基线）" } else { "Disabling forces --fixed_code and -p 0 (baseline)" }, o.cjpegli_optimize, cx, |s, _, cx| s.toggle_option("cjpegli_optimize", cx)))
                        .child(self.toggle_row("tg-cjpegli-aq", if zh { "自适应量化" } else { "Adaptive quantisation" }, if zh { "关闭时传 --noadaptive_quantization" } else { "Disabling passes --noadaptive_quantization" }, o.cjpegli_adaptive_quant, cx, |s, _, cx| s.toggle_option("cjpegli_adaptive", cx)));
                    if o.cjpegli_backend == "sjpeg" {
                        body = body.child(row().gap(px(8.)).items_center().child(text("PSNR target", p.sub, 12.)).child(self.num_box("cjpegli_psnr", 90., "dB", p)));
                    }
                } else if o.jpeg_encoder == "EntropyOnly" {
                    body = body
                        .child(self.callout(StatusKind::Info, if zh { "jpegtran 只重写 Huffman 熵编码表并做结构清理：DCT 系数、量化表、采样、尺寸与像素不变。需要系统可用的 jpegtran。" } else { "jpegtran rewrites Huffman tables and structure only; DCT, quantisation and pixels stay unchanged. Requires jpegtran." }))
                        .child(self.field_with_label(if zh { "优化档位" } else { "Level" }, self.select_field("sel-entropy-level", if o.jpeg_entropy_level == "Basic" { "基础（Huffman + 结构）" } else { "激进（再清理重复段 / 尾随数据）" }, "jpeg_entropy_level", o.jpeg_entropy_level.clone(), cx), p))
                        .child(self.toggle_row("tg-entropy-icc", if zh { "ICC 自动优化" } else { "Normalise ICC" }, if zh { "标准 sRGB / P3 / BT.2020 源归一为标准 ICC；此构建仅记录选项，不重写 ICC" } else { "Recorded only in this build; ICC bytes are preserved" }, o.jpeg_entropy_icc, cx, |s, _, cx| s.toggle_option("jpeg_entropy_icc", cx)))
                        .child(self.toggle_row("tg-entropy-gm", if zh { "处理 GainMap（MPF 主图 + 增益图）" } else { "Process GainMap (MPF base + gain map)" }, if zh { "关闭时 GainMap JPEG 不在本构建中拆分处理" } else { "GainMap containers are not split in this build" }, o.jpeg_entropy_gainmap, cx, |s, _, cx| s.toggle_option("jpeg_entropy_gainmap", cx)))
                        .child(self.field_with_label(if zh { "GainMap 元数据承载" } else { "GainMap metadata carrier" }, self.select_field("sel-entropy-gm-meta", gm_meta_label(&o.jpeg_entropy_gainmap_metadata), "jpeg_entropy_gm_meta", o.jpeg_entropy_gainmap_metadata.clone(), cx), p))
                        .child(self.toggle_row("tg-replace-source", if zh { "替换源文件（危险：覆盖原图）" } else { "Replace source files (dangerous)" }, if zh { "仅熵编码可用：逐文件覆盖源 JPEG，输出目录被忽略；开启前需确认风险" } else { "Entropy-only: overwrites source JPEGs; requires confirmation" }, o.jpeg_replace_source, cx, |s, _, cx| s.toggle_option("jpeg_replace_source", cx)));
                } else {
                    body = body
                        .child(bold("FFmpeg · mjpeg", p.text, 13.))
                        .child(grid2(p,
                            self.field_with_label("Huffman 表", self.select_field("sel-jpeg-huffman", o.jpeg_huffman.clone(), "jpeg_huffman", o.jpeg_huffman.clone(), cx), p),
                            self.field_with_label("DCT 算法", self.select_field("sel-jpeg-dct", o.jpeg_dct.clone(), "jpeg_dct", o.jpeg_dct.clone(), cx), p),
                        ))
                        .child(hint(if zh { "FFmpeg mjpeg 只输出基线 JPEG；渐进输出请选择 cjpegli，无损重封装请选择 JPEG XL 预设。" } else { "FFmpeg mjpeg writes baseline JPEG only. Use cjpegli for progressive output." }, p));
                }
            }
            "png" | "apng" => {
                let mut c = col().gap(px(10.))
                    .child(grid3(p,
                        self.field_with_label(if zh { "预测模式" } else { "Prediction" }, self.select_field("sel-png-pred", o.png_pred.clone(), "png_pred", o.png_pred.clone(), cx), p),
                        self.field_with_label(if zh { "PNG DPI（0 = 不写）" } else { "DPI (0 = unset)" }, self.num_box("png_dpi", 100., "dpi", p), p),
                        self.field_with_label(if zh { "后处理优化" } else { "Post-optimiser" }, self.select_field("sel-png-opt", png_opt_label(&o.png_optimizer), "png_optimizer", o.png_optimizer.clone(), cx), p),
                    ));
                if o.format == "apng" {
                    c = c.child(self.callout(StatusKind::Info, if zh { "APNG 使用独立 apng 编码器，-plays 对应循环次数；oxipng 仅作用于静态 PNG。" } else { "APNG uses its own encoder; oxipng only applies to still PNG." }));
                }
                body = body.child(c);
            }
            "webp" => {
                body = body
                    .child(grid2(p,
                        self.field_with_label(if zh { "WebP 预设" } else { "WebP preset" }, self.select_field("sel-webp-preset", o.webp_preset.clone(), "webp_preset", o.webp_preset.clone(), cx), p),
                        self.field_with_label(if zh { "无损压缩级别 0–6" } else { "Lossless level 0–6" }, self.num_box("webp_compression", 90., "", p), p),
                    ))
                    .child(hint(if o.lossless { if zh { "无损模式：压缩级别越高越慢、体积越小；picture/photo 预设会被忽略。" } else { "Lossless: higher level is slower and smaller; lossy presets are ignored." } } else { if zh { "有损模式：preset 只对有损生效，压缩级别需要勾选无损。" } else { "Lossy: preset applies; compression level requires lossless." } }, p));
            }
            "avif" => {
                let enc = o.encoder.to_lowercase();
                if enc.contains("svt") {
                    body = body.child(grid3(p,
                        self.field_with_label("SVT preset (0–13)", self.num_box("avif_svt_preset", 90., "", p), p),
                        self.field_with_label("SVT tune", self.select_field("sel-svt-tune", o.avif_svt_tune.clone(), "avif_svt_tune", o.avif_svt_tune.clone(), cx), p),
                        self.field_with_label(if zh { "备注" } else { "Note" }, div().h(px(32.)).flex().items_center().child(micro(if zh { "libsvtav1 仅 4:2:0" } else { "4:2:0 only" }, p)), p),
                    )).child(self.callout(StatusKind::Info, if zh { "libsvtav1 仅支持 4:2:0；无损选项以 lossless=1 传入。" } else { "libsvtav1 supports 4:2:0 only; lossless is passed as lossless=1." }));
                } else if enc.contains("libaom") || o.encoder.is_empty() {
                    body = body
                        .child(grid3(p,
                            self.field_with_label("cpu-used (0–8)", self.num_box("avif_cpu_used", 90., "", p), p),
                            self.field_with_label("tune", self.select_field("sel-avif-tune", o.avif_tune.clone(), "avif_tune", o.avif_tune.clone(), cx), p),
                            self.field_with_label("AQ mode", self.select_field("sel-avif-aq", o.avif_aq_mode.clone(), "avif_aq", o.avif_aq_mode.clone(), cx), p),
                        ))
                        .child(grid3(p,
                            self.field_with_label("denoise-noise-level", self.num_box("avif_denoise", 90., "", p), p),
                            self.field_with_label(if zh { "行级多线程" } else { "Row MT" }, div().h(px(32.)).flex().items_center().child(self.toggle_switch("sw-rowmt", o.avif_row_mt, cx, |s, _, cx| s.toggle_option("avif_row_mt", cx))), p),
                            self.field_with_label(if zh { "静态图标记" } else { "Still picture" }, div().h(px(32.)).flex().items_center().child(self.toggle_switch("sw-still", o.avif_still, cx, |s, _, cx| s.toggle_option("avif_still", cx))), p),
                        ))
                        .child(row().gap(px(18.))
                            .child(self.checkbox("chk-cdef", "CDEF", o.avif_cdef, cx, |s, _, cx| s.toggle_option("avif_cdef", cx)))
                            .child(self.checkbox("chk-intrabc", "IntraBC", o.avif_intrabc, cx, |s, _, cx| s.toggle_option("avif_intrabc", cx))));
                } else if enc.contains("nvenc") {
                    body = body.child(grid3(p,
                        self.field_with_label(if zh { "硬件预设" } else { "HW preset" }, self.select_field("sel-hw-preset", o.avif_hw_preset.clone(), "avif_hw_preset", o.avif_hw_preset.clone(), cx), p),
                        self.field_with_label("AQ strength (1–15)", self.num_box("avif_nvenc_aq", 90., "", p), p),
                        self.field_with_label("Spatial AQ", div().h(px(32.)).flex().items_center().child(self.toggle_switch("sw-spatial-aq", o.avif_nvenc_spatial_aq, cx, |s, _, cx| s.toggle_option("avif_nvenc_spatial_aq", cx))), p),
                    )).child(hint(if zh { "NVENC 无真无损；勾选无损会落到 -cq 1 并在任务日志中提示。" } else { "NVENC has no lossless mode; lossless falls back to -cq 1 with a warning." }, p));
                } else {
                    body = body.child(grid2(p,
                        self.field_with_label(if zh { "硬件预设" } else { "HW preset" }, self.select_field("sel-hw-preset", o.avif_hw_preset.clone(), "avif_hw_preset", o.avif_hw_preset.clone(), cx), p),
                        self.field_with_label(if enc.contains("qsv") { "Low power" } else { if zh { "预设级别 1–7" } else { "Level 1–7" } },
                            if enc.contains("qsv") { div().h(px(32.)).flex().items_center().child(self.toggle_switch("sw-lowpower", o.avif_low_power, cx, |s, _, cx| s.toggle_option("avif_low_power", cx))).into_any_element() } else { self.num_box("avif_hw_level", 90., "", p).into_any_element() }, p),
                    ));
                }
                body = body.child(hint(if zh { "AVIF 编码器参数只发送给对应后端的真实选项；硬件编码需要相应 GPU 与驱动。" } else { "AVIF options are sent only to the selected backend; hardware encoders require a matching GPU." }, p));
            }
            "jxl" => {
                if o.jxl_encoder_cjxl {
                    body = body.child(grid3(p,
                        self.field_with_label("effort (1–9)", self.num_box("cjxl_effort", 90., "", p), p),
                        self.field_with_label(if zh { "光子噪声 ISO（0 = 关）" } else { "Photon noise ISO (0 = off)" }, self.num_box("cjxl_photon_iso", 100., "", p), p),
                        self.field_with_label(if zh { "自动噪声 / 渐进" } else { "Auto noise / progressive" }, div().h(px(32.)).flex().items_center().gap(px(14.))
                            .child(self.checkbox("chk-cjxl-prog", if zh { "渐进" } else { "Progressive" }, o.cjxl_progressive, cx, |s, _, cx| s.toggle_option("cjxl_progressive", cx)))
                            .child(self.checkbox("chk-cjxl-noise", if zh { "自动 ISO" } else { "Auto ISO" }, o.cjxl_auto_photon, cx, |s, _, cx| s.toggle_option("cjxl_auto_photon", cx))), p),
                    ));
                } else {
                    body = body
                        .child(grid3(p,
                            self.field_with_label("libjxl effort (1–9)", self.num_box("jxl_effort", 90., "", p), p),
                            self.field_with_label("modular", div().h(px(32.)).flex().items_center().child(self.toggle_switch("sw-modular", o.jxl_modular, cx, |s, _, cx| s.toggle_option("jxl_modular", cx))), p),
                            self.field_with_label(if zh { "动图编码" } else { "Animation" }, div().h(px(32.)).flex().items_center().child(micro(if o.mode == "animation" { "libjxl_anim" } else { "libjxl" }, p)), p),
                        ))
                        .child(hint(if zh { "FFmpeg libjxl 之外，cjxl 还支持 JPEG 无损重封装、渐进式与光子噪声。" } else { "cjxl adds JPEG lossless repacking, progressive and photon noise." }, p));
                }
                let is_jpeg = o.format == "jpg" || o.format == "jxl";
                if is_jpeg {
                    body = body.child(self.toggle_row("tg-jxl-lossless-jpeg", if zh { "JPEG → JXL 无损重封装（不解码）" } else { "JPEG → JXL lossless repack" }, if zh { "仅 cjxl 与 JPEG 输入生效；若请求元数据剥离会放弃重封装并提示" } else { "cjxl with JPEG input only; metadata stripping disables repack with a notice" }, o.jxl_lossless_jpeg, cx, |s, _, cx| s.toggle_option("jxl_lossless_jpeg", cx)));
                }
                if o.format == "jxl" {
                    body = body.child(self.toggle_row("tg-jxl-hdr", if zh { "保留 Ultra HDR 增益图" } else { "Preserve Ultra HDR gain map" }, if zh { "处理 Ultra HDR JPEG 时解码后保留增益图（原版行为记录在预设中）" } else { "Preserve gain map when re-encoding Ultra HDR input" }, o.jxl_preserve_ultrahdr, cx, |s, _, cx| s.toggle_option("jxl_preserve_ultrahdr", cx)));
                }
            }
            "tiff" => {
                body = body.child(grid2(p,
                    self.field_with_label(if zh { "压缩算法" } else { "Compression" }, self.select_field("sel-tiff-comp", o.tiff_compression.clone(), "tiff_compression", o.tiff_compression.clone(), cx), p),
                    self.field_with_label(if zh { "TIFF DPI（0 = 不写）" } else { "DPI (0 = unset)" }, self.num_box("tiff_dpi", 100., "dpi", p), p),
                ));
            }
            "jxr" => {
                body = body.child(self.callout(StatusKind::Info, if zh { "JPEG XR 通过 JxrEncApp 编码：先转为 16-bit TIFF 再交给 JxrEncApp；缺失时回退 FFmpeg libjxr。" } else { "JPEG XR encodes through JxrEncApp from a 16-bit TIFF; falls back to FFmpeg libjxr." }))
                    .child(hint(if zh { "质量 0–100 映射为 JxrEncApp -q 0.00–1.00；无损勾选时固定 1.00。" } else { "Quality 0–100 maps to JxrEncApp -q 0.00–1.00; lossless fixes 1.00." }, p));
            }
            "gif" => {
                body = body
                    .child(row().gap(px(20.))
                        .child(self.checkbox("chk-gif-palette", if zh { "调色板优化（palettegen / paletteuse）" } else { "Palette optimisation" }, o.gif_palette, cx, |s, _, cx| s.toggle_option("gif_palette", cx)))
                        .child(self.checkbox("chk-gif-dither", if zh { "抖动（关闭时 dither=none）" } else { "Dither (off = dither=none)" }, o.gif_dither, cx, |s, _, cx| s.toggle_option("gif_dither", cx))))
                    .child(hint(if zh { "GIF 为 256 色格式；关闭调色板优化时由编码器自行量化，质量与体积通常更差。" } else { "GIF is 256 colours; disabling palette optimisation usually hurts quality and size." }, p));
            }
            "webm" => {
                body = body.child(self.callout(StatusKind::Warning, if zh { "Telegram Sticker (WEBM) 约束：VP9 + alpha、长边 ≤512、≤3 秒、≤30 fps、无音轨、≤256 KB。超过 256 KB 会自动提高 CRF 重试。" } else { "Telegram Sticker (WEBM): VP9 + alpha, long edge ≤512, ≤3 s, ≤30 fps, no audio, ≤256 KB. Oversize output retries with higher CRF." }));
            }
            "dng" => {
                body = body.child(hint(if zh { "DNG 输出使用「RAW / DNG」页的 dngtool 编码选项。" } else { "DNG output uses the RAW / DNG tab." }, p));
            }
            _ => {}
        }
        card(p).p(px(16.)).child(body)
    }

    fn param_extras(&self, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let o = &self.options;
        let mut col_body = col().gap(px(14.));
        col_body = col_body.child(
            card(p).p(px(16.)).child(self.panel_card(if zh { "PNG 后处理优化器" } else { "PNG post-optimiser" }, if zh { "独立于编码器；仅在静态 PNG 出口生效，需要 oxipng" } else { "Independent of the encoder; still PNG only; requires oxipng" })
                .child(self.field_with_label(if zh { "优化档位" } else { "Level" }, self.select_field("sel-png-opt-extra", png_opt_label(&o.png_optimizer), "png_optimizer", o.png_optimizer.clone(), cx), p))
                .child(hint(if zh { "off：跳过；default：oxipng -o 2；max：oxipng -o 4；zopfli15 / zopfli30：追加 --zopfli 迭代。" } else { "off skips; default = oxipng -o 2; max = -o 4; zopfli15/30 add --zopfli iterations." }, p))),
        );
        col_body = col_body.child(
            card(p).p(px(16.)).child(self.panel_card("Ultra HDR · Gain Map", if zh { "单图增益图编码（JPEG / AVIF / JXL 出口）" } else { "Single-image gain map (JPEG / AVIF / JXL exports)" })
                .child(self.toggle_row("tg-gainmap", if zh { "启用 GainMap（Ultra HDR）" } else { "Enable GainMap (Ultra HDR)" }, if zh { "由原版纯托管 GainMap 引擎执行：JPEG APP2/XMP/MPF、AVIF tmap、JXL jhgm；自动生成 SDR 底图与增益图，需 HDR 源（PQ/HLG）及可命名的目标色彩空间。" } else { "Encoded by the original managed GainMap engine: JPEG APP2/XMP/MPF, AVIF tmap, JXL jhgm. Needs an HDR source (PQ/HLG) and a namable target colour space." }, o.gainmap_enable, cx, |s, _, cx| s.toggle_option("gainmap_enable", cx)))
                .child(opacity(grid3(p,
                    self.field_with_label(if zh { "增益图通道" } else { "Gain map channels" }, self.select_field("sel-gm-type", if o.gainmap_type == "rgb" { "RGB 多通道" } else { "灰度" }, "gainmap_type", o.gainmap_type.clone(), cx), p),
                    self.field_with_label(if zh { "元数据标记" } else { "Metadata" }, self.select_field("sel-gm-meta", o.gainmap_metadata.clone(), "gainmap_metadata", o.gainmap_metadata.clone(), cx), p),
                    self.field_with_label(if zh { "底图色域" } else { "Base gamut" }, self.select_field("sel-gm-base", if o.gainmap_base_gamut == "bt2020" { "Rec.2020 SDR" } else { "sRGB SDR" }, "gainmap_base", o.gainmap_base_gamut.clone(), cx), p),
                ), 0.55))
                .child(opacity(row().gap(px(12.)).flex_wrap()
                    .child(self.toggle_row("tg-gm-follow", if zh { "增益图质量跟随主图" } else { "Gain quality follows main" }, "", o.gainmap_follow_main, cx, |s, _, cx| s.toggle_option("gainmap_follow_main", cx)))
                    .child(row().gap(px(8.)).items_center().child(text(if zh { "独立质量" } else { "Gain quality" }, p.sub, 12.)).child(self.num_box("gainmap_quality", 76., "", p)))
                    .child(row().gap(px(8.)).items_center().child(text(if zh { "目标亮度" } else { "Target nits" }, p.sub, 12.)).child(self.num_box("gainmap_nits", 86., "nit", p)))
                    .child(self.field_with_label(if zh { "增益图分辨率" } else { "Gain resolution" }, self.select_field("sel-gm-down", format!("1/{}", o.gainmap_downsample), "gainmap_downsample", o.gainmap_downsample.to_string(), cx), p)), 0.55))),
        );
        col_body = col_body.child(
            card(p).p(px(16.)).child(self.panel_card(if zh { "EXIF 缩略图" } else { "EXIF thumbnail" }, if zh { "编码完成后用 exiftool 写入 IFD1 缩略图，需要 exiftool" } else { "Embeds an IFD1 thumbnail with exiftool after encoding" })
                .child(self.toggle_row("tg-thumbnail", if zh { "生成并嵌入缩略图" } else { "Generate and embed thumbnail" }, if zh { "长边 16–512 px，质量 1–100" } else { "Long edge 16–512 px, quality 1–100" }, o.thumbnail, cx, |s, _, cx| s.toggle_option("thumbnail", cx)))
                .child(opacity(row().gap(px(14.)).flex_wrap()
                    .child(self.field_with_label(if zh { "缩略图长边" } else { "Long edge" }, self.num_box("thumbnail_size", 90., "px", p), p))
                    .child(self.field_with_label(if zh { "缩略图质量" } else { "Quality" }, self.num_box("thumbnail_quality", 90., "%", p), p)), 0.6))),
        );
        col_body = col_body.child(card(p).p(px(16.)).child(self.panel_card(if zh { "输出兼容性" } else { "Output compatibility" }, "")
            .child(self.toggle_row("tg-append-png", if zh { "追加 .png 后缀（仅 JXL / AVIF）" } else { "Append .png extension (JXL / AVIF only)" }, if zh { "先按真实格式编码，再重命名为 xxx.jxl.png / xxx.avif.png，用于只识别 .png 的软件" } else { "Encodes the real format, then renames to xxx.jxl.png / xxx.avif.png" }, o.append_png_ext, cx, |s, _, cx| s.toggle_option("append_png_ext", cx)))
            .child(self.toggle_row("tg-overwrite", if zh { "覆盖已存在的输出文件" } else { "Overwrite existing outputs" }, if zh { "关闭后：目标已存在时任务直接失败并点名，不会自动改名" } else { "When off, existing targets fail explicitly instead of being renamed" }, o.allow_overwrite, cx, |s, _, cx| s.toggle_option("allow_overwrite", cx)))));
        col_body
    }

    fn param_color(&self, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let o = &self.options;
        let strategies = [
            ("Recommended", "推荐 · 自动决策", "自动识别源色彩，按格式能力选择标注与转换（默认）", "Recommended · automatic"),
            ("Carry", "携带源 ICC", "优先保留源 ICC；像素只做必要的格式转换", "Carry source ICC"),
            ("CicpOnly", "仅 CICP", "用 H.273 原色 / 传递 / 矩阵三元组描述色彩，不写 ICC", "CICP only"),
            ("Manual", "手动精确参数", "完全采用下面手动指定的原色、传递函数、矩阵与范围", "Manual parameters"),
        ];
        let mut strat_row = row().gap(px(8.)).flex_wrap();
        for (val, zh_label, desc, en_label) in strategies {
            let active = o.color_strategy == val;
            strat_row = strat_row.child(
                div().id(SharedString::from(format!("strat-{val}"))).flex().flex_col().gap(px(2.)).w(px(245.)).px(px(12.)).py(px(9.)).rounded(px(9.)).cursor_pointer().border_1()
                    .when(active, |d| d.bg(rgb(p.accent_soft)).border_color(rgb(p.accent)))
                    .when(!active, |d| d.bg(rgb(p.field)).border_color(rgb(p.border)).hover(|s| s.border_color(rgb(p.border_hi))))
                    .child(div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(if active { p.accent } else { p.text })).child(if zh { zh_label } else { en_label }))
                    .child(micro(desc, p))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.options.color_strategy = val.into();
                        if val == "Manual" { this.options.use_advanced_color = true; }
                        this.after_option_change(cx);
                    })),
            );
        }
        let advanced = opacity(
            col().gap(px(12.))
                .child(grid3(p,
                    self.field_with_label(if zh { "快速色彩空间" } else { "Quick colour space" }, self.select_field("sel-color-space", if o.color_space == "auto" { "auto · 保持源色彩".into() } else { o.color_space.clone() }, "color_space", o.color_space.clone(), cx), p),
                    self.field_with_label(if zh { "原色 primaries" } else { "Primaries" }, self.select_field("sel-color-prim", o.color_primaries.clone(), "color_primaries", o.color_primaries.clone(), cx), p),
                    self.field_with_label(if zh { "传递函数 transfer" } else { "Transfer" }, self.select_field("sel-color-trc", o.color_trc.clone(), "color_trc", o.color_trc.clone(), cx), p),
                ))
                .child(grid3(p,
                    self.field_with_label(if zh { "输入矩阵" } else { "Input matrix" }, self.select_field("sel-color-matrix", o.color_matrix.clone(), "color_matrix", o.color_matrix.clone(), cx), p),
                    self.field_with_label(if zh { "色调映射（HDR→SDR）" } else { "Tone mapping (HDR→SDR)" }, self.select_field("sel-tone-map", o.color_tone_map.clone(), "tone_map", o.color_tone_map.clone(), cx), p),
                    self.field_with_label(if zh { "执行路径" } else { "Engine" }, self.select_field("sel-color-engine", o.color_engine.clone(), "color_engine", o.color_engine.clone(), cx), p),
                ))
                .child(grid3(p,
                    self.field_with_label(if zh { "RAW 输出色域" } else { "RAW colour target" }, self.select_field("sel-raw-target", o.raw_color_target.clone(), "raw_color_target", o.raw_color_target.clone(), cx), p),
                    self.field_with_label(if zh { "色彩范围" } else { "Range" }, self.select_field("sel-color-range", o.color_range.clone(), "color_range", o.color_range.clone(), cx), p),
                    self.field_with_label(if zh { "自动 ICC 版本" } else { "Generated ICC version" }, self.select_field("sel-icc-version", o.icc_version.clone(), "icc_version", o.icc_version.clone(), cx), p),
                ))
                .child(self.toggle_row("tg-gamut-map", if zh { "超出目标色域时做色域压缩（GMO）" } else { "Gamut map out-of-gamut colours (GMO)" }, if zh { "关闭 = 硬裁切（原版默认）；仅在自研引擎路径生效" } else { "Off = hard clip (default); engine path only" }, o.color_gamut_map, cx, |s, _, cx| s.toggle_option("color_gamut_map", cx))),
            0.55,
        );
        col().gap(px(14.))
            .child(card(p).p(px(16.)).child(self.panel_card(if zh { "色彩策略" } else { "Colour strategy" }, if zh { "源色彩始终自动探测；选择像素与 ICC / CICP 的交付方式" } else { "Source colour is always probed; choose how pixels and metadata are delivered" })
                .child(strat_row)
                .child(self.callout(StatusKind::Info, if zh { "CICP (H.273) 始终启用。四种策略与全部色彩判决均由原版纯托管引擎执行：逐像素 H1 内核、自动 ICC 生成器、PNG cICP 写入、JPEG / WebP / AVIF / JXL 的 ICC 与 CICP 双写审计、HDR 色调映射与 GainMap 均由原版代码完成；GPUI 仅提交参数并显示日志。" } else { "CICP is always on. All four strategies run through the original managed engine: H1 per-pixel kernels, automatic ICC generator, PNG cICP writer, container ICC/CICP dual-write audit, HDR tone mapping and GainMap. GPUI only passes parameters and shows logs." }))))
            .child(card(p).p(px(16.)).child(self.panel_card(if zh { "精确色彩参数" } else { "Exact colour parameters" }, if zh { "勾选后允许指定原色、传递函数、矩阵与色调映射" } else { "Enable to specify primaries, transfer, matrix and tone mapping" })
                .child(self.toggle_row("tg-advanced-color", if zh { "启用精确色彩参数" } else { "Enable exact colour parameters" }, "", o.use_advanced_color, cx, |s, _, cx| s.toggle_option("use_advanced_color", cx)))
                .child(advanced)))
    }

    fn param_metadata(&self, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let o = &self.options;
        let exif = self.settings.tool("exiftool").is_some();
        col().gap(px(14.))
            .child(card(p).p(px(16.)).child(self.panel_card(if zh { "元数据策略" } else { "Metadata policy" }, "")
                .child(self.field_with_label(if zh { "对输出的元数据" } else { "Metadata on output" }, self.select_field("sel-metadata-mode", if o.metadata_mode == "StripAll" { "删除全部元数据（StripAll）" } else { "保留全部元数据（PreserveAll）" }, "metadata_mode", o.metadata_mode.clone(), cx), p))
                .child(hint(if zh { "StripAll 会加 -map_metadata -1，并在编码后用 exiftool -all= 清理容器元数据；PreserveAll 不改动元数据。" } else { "StripAll adds -map_metadata -1 and runs exiftool -all= after encoding; PreserveAll leaves metadata untouched." }, p))))
            .child(card(p).p(px(16.)).child(self.panel_card(if zh { "隐私清理（ExifTool）" } else { "Privacy clean-up (ExifTool)" }, if zh { "仅在 exiftool 可用时生效；每项都是显式选择" } else { "Only takes effect when exiftool is available" })
                .child(if exif { self.callout(StatusKind::Success, if zh { "ExifTool 已找到：编码完成后执行所选的剥离项。" } else { "ExifTool found: selected strip operations run after encoding." }) } else { self.callout(StatusKind::Warning, if zh { "未找到 ExifTool：隐私剥离与缩略图嵌入不会执行，任务日志会明确提示。可在「设置 → 外部工具」中指定路径。" } else { "ExifTool not found: strip and thumbnail steps are skipped with a warning in the task log." }) })
                .child(row().gap(px(8.)).flex_wrap()
                    .child(self.checkbox("chk-strip-gps", if zh { "删除 GPS 位置" } else { "Strip GPS" }, o.strip_gps, cx, |s, _, cx| s.toggle_option("strip_gps", cx)))
                    .child(self.checkbox("chk-strip-time", if zh { "删除拍摄时间" } else { "Strip dates" }, o.strip_time, cx, |s, _, cx| s.toggle_option("strip_time", cx)))
                    .child(self.checkbox("chk-strip-camera", if zh { "删除相机 / 镜头 / 拍摄参数" } else { "Strip camera & exposure" }, o.strip_camera, cx, |s, _, cx| s.toggle_option("strip_camera", cx)))
                    .child(self.checkbox("chk-strip-exif", if zh { "删除全部 EXIF" } else { "Strip all EXIF" }, o.strip_all_exif, cx, |s, _, cx| s.toggle_option("strip_all_exif", cx)))
                    .child(self.checkbox("chk-strip-xmp", if zh { "删除 XMP" } else { "Strip XMP" }, o.strip_xmp, cx, |s, _, cx| s.toggle_option("strip_xmp", cx))))))
            .child(card(p).p(px(16.)).child(self.panel_card(if zh { "元数据编辑入口" } else { "Metadata editor" }, "")
                .child(hint(if zh { "「元数据」页提供原版的 95 个字段 / 9 大分类编辑器：读取、修改、应用、撤销、清空字段、嵌入 ICC。该功能直接作用于源文件，请在副本上操作。" } else { "The Metadata page offers the original 95 fields in 9 categories. Changes are written to the selected file." }, p))))
    }

    fn param_motion(&self, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let o = &self.options;
        col().gap(px(14.))
            .child(card(p).p(px(16.)).child(self.panel_card(if zh { "图片最长边限制" } else { "Maximum image dimension" }, if zh { "按比例缩小超过限制的图片；不放大小图" } else { "Downscales images above the limit; never enlarges" })
                .child(self.toggle_row("tg-maxdim", if zh { "启用最长边限制" } else { "Enable max dimension" }, "", o.enable_max_dimension, cx, |s, _, cx| s.toggle_option("enable_max_dimension", cx)))
                .child(opacity(row().gap(px(12.)).items_center()
                    .child(self.num_box("max_dimension", 110., "px", p))
                    .child(hint(if zh { "默认 1920；范围 1–7680。缩放使用 lanczos，输出宽高取偶数。" } else { "Default 1920, range 1–7680, lanczos, even dimensions." }, p)), 0.6))))
            .child(card(p).p(px(16.)).child(self.panel_card(if zh { "动图 / 视频参数" } else { "Animation / video" }, if zh { "仅在「动图 / 视频」模式下生效；静态模式忽略" } else { "Only in Animation / video mode" })
                .child(grid3(p,
                    self.field_with_label(if zh { "帧率（留空 = 自动）" } else { "FPS (empty = auto)" }, self.num_box("anim_fps", 110., "fps", p), p),
                    self.field_with_label(if zh { "循环次数（-1 不指定 / 0 无限）" } else { "Loop (-1 unset / 0 infinite)" }, self.num_box("anim_loop", 110., "", p), p),
                    self.field_with_label(if zh { "缩放宽度（0 = 原尺寸）" } else { "Scale width (0 = original)" }, self.num_box("anim_scale_w", 110., "px", p), p),
                ))
                .child(row().gap(px(12.)).items_end()
                    .child(self.field_with_label(if zh { "最大时长（秒，留空 = 不限）" } else { "Max duration (s, empty = none)" }, self.num_box("anim_duration", 130., "s", p), p))
                    .child(div().flex_1()))
                .child(self.callout(StatusKind::Info, if zh { "WebM 贴纸固定：长边 ≤512、≤3 秒、≤30 fps、单文件 ≤256 KB；超限会自动提高 CRF 重试。" } else { "WebM sticker constraints: ≤512 px long edge, ≤3 s, ≤30 fps, ≤256 KB; retries raise CRF automatically." }))))
    }

    fn param_raw(&self, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let o = &self.options;
        let dng = self.settings.tool("dngtool");
        col().gap(px(14.))
            .child(card(p).p(px(16.)).child(self.panel_card(if zh { "RAW 处理引擎" } else { "RAW engine" }, "")
                .child(if let Some(path) = &dng { self.callout(StatusKind::Success, format!("dngtool 已找到：{}", path.display())) } else { self.callout(StatusKind::Warning, if zh { "未找到 dngtool：DNG 输出不可用；其他 RAW 输入会尝试由 FFmpeg 直接解码（可能失败）。" } else { "dngtool not found: DNG output is unavailable; other RAW inputs fall back to FFmpeg (may fail)." }) })
                .child(hint(if zh { "DNG 输入走 Adobe DNG SDK（dngtool -rdp），其余 RAW 走 LibRaw 去马赛克（dngtool -d），输出 16-bit TIFF 后进入正常编码链。仅 RAW 模式或输出 DNG 时生效。" } else { "DNG input uses dngtool -rdp; other RAW uses LibRaw demosaic to 16-bit TIFF. Active in RAW mode or DNG output." }, p))))
            .child(card(p).p(px(16.)).child(self.panel_card(if zh { "DNG 输出选项" } else { "DNG output options" }, if zh { "仅输出格式为 DNG 时生效（依赖 dngtool）" } else { "DNG output only (requires dngtool)" })
                .child(grid3(p,
                    self.field_with_label(if zh { "压缩方式" } else { "Compression" }, self.select_field("sel-dng-comp", if o.dng_compression == 1 { "JPEG XL（DNG 1.7）" } else { "无损 JPEG" }, "dng_compression", o.dng_compression.to_string(), cx), p),
                    self.field_with_label(if zh { "位深" } else { "Bit depth" }, self.select_field("sel-dng-bits", format!("{}-bit", o.dng_bit_depth), "dng_bit_depth", o.dng_bit_depth.to_string(), cx), p),
                    self.field_with_label(if zh { "高光模式（LibRaw）" } else { "Highlight mode" }, self.select_field("sel-dng-highlight", ["裁剪", "高光恢复", "blend"][o.dng_highlight.min(2) as usize], "dng_highlight", o.dng_highlight.to_string(), cx), p),
                ))
                .child(grid3(p,
                    self.field_with_label(if zh { "JXL 质量（0 = 无损）" } else { "JXL quality (0 = lossless)" }, self.num_box("dng_jxl_quality", 110., "", p), p),
                    self.field_with_label(if zh { "JXL effort 1–9" } else { "JXL effort" }, self.num_box("dng_jxl_effort", 110., "", p), p),
                    self.field_with_label(if zh { "JXL 解码速度 1–4" } else { "JXL decode speed" }, self.num_box("dng_jxl_decode_speed", 110., "", p), p),
                ))
                .child(self.toggle_row("tg-dng-linear", if zh { "输出线性 DNG（不保留 CFA）" } else { "Linear DNG (no CFA)" }, if zh { "体积更小但不可重新去马赛克；dngtool 可能拒绝已线性化的输入" } else { "Smaller, not re-demosaicable" }, o.dng_linear, cx, |s, _, cx| s.toggle_option("dng_linear", cx)))
                .child(self.toggle_row("tg-dng-lens", if zh { "镜头校正（源 RAW 三表 → OpcodeList3）" } else { "Lens correction (opcodes)" }, if zh { "会改变渲染像素；源无镜头表时 dngtool 点名 lens-tables=absent 且不改像素" } else { "Changes pixels; requires source lens tables" }, o.dng_lens, cx, |s, _, cx| s.toggle_option("dng_lens", cx)))
                .child(hint(if zh { "高光模式仅对非 DNG 的 LibRaw 解码与线性化路径有意义；CFA 保留型 DNG 输出不受其影响。" } else { "Highlight mode only affects non-DNG LibRaw decode and linear paths." }, p))))
    }

    fn param_performance(&self, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let o = &self.options;
        let total = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
        let adaptive = (total as u32 / self.settings.concurrency.max(1)).max(1);
        col().gap(px(14.))
            .child(card(p).p(px(16.)).child(self.panel_card(if zh { "CPU 线程" } else { "CPU threads" }, if zh { "控制每任务传给编码器的 -threads；自动模式按并发任务均分核心" } else { "Controls -threads per job; auto divides cores across concurrent jobs" })
                .child(row().gap(px(20.))
                    .child(self.checkbox("chk-auto-threads", if zh { "自动线程数" } else { "Auto threads" }, o.auto_threads, cx, |s, _, cx| s.toggle_option("auto_threads", cx)))
                    .child(self.checkbox("chk-single-thread", if zh { "单线程" } else { "Single thread" }, o.single_thread, cx, |s, _, cx| s.toggle_option("single_thread", cx)))
                    .child(self.num_box("threads", 90., "", p)))
                .child(hint(threads_hint(zh, total, self.settings.concurrency, o.threads, adaptive), p))))
            .child(card(p).p(px(16.)).child(self.panel_card(if zh { "批处理并发" } else { "Batch concurrency" }, if zh { "同时运行的任务数（1–128），写入全局设置" } else { "Simultaneous jobs (1–128), stored in settings" })
                .child(row().gap(px(12.)).items_center()
                    .child(self.num_box("concurrency", 100., "", p))
                    .child(hint(if zh { "默认 2；并发数大于核心数时每任务 1 线程。" } else { "Default 2; at least one thread per job." }, p)))
                .child(self.toggle_row("tg-keep-awake", if zh { "转换期间保持系统唤醒" } else { "Keep system awake while converting" }, if zh { "任务运行期间阻止系统进入睡眠，全部结束后恢复" } else { "Prevents sleep while jobs run" }, self.settings.keep_awake, cx, |s, _, cx| s.toggle_option("keep_awake", cx)))))
    }

    fn checkbox<F>(&self, id: &'static str, label: impl Into<SharedString>, on: bool, cx: &mut Context<Self>, action: F) -> Stateful<Div>
    where F: Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static {
        let p = self.pal();
        let label: SharedString = label.into();
        div().id(id).flex().flex_row().items_center().gap(px(7.)).h(px(28.)).px(px(6.)).rounded(px(6.)).cursor_pointer().hover(|s| s.bg(rgb(p.card_hi)))
            .child(checkbox_box(on, p))
            .child(text(label, p.text, 12.5))
            .on_click(cx.listener(move |this, _, window, cx| { action(this, window, cx); cx.notify(); }))
    }
}

fn grid2(p: Palette, a: impl IntoElement, b: impl IntoElement) -> Div {
    div().flex().flex_row().gap(px(12.)).items_end().child(div().flex_1().min_w_0().child(a)).child(div().flex_1().min_w_0().child(b))
}
fn grid3(p: Palette, a: impl IntoElement, b: impl IntoElement, c: impl IntoElement) -> Div {
    let _ = p;
    div().flex().flex_row().gap(px(12.)).items_end().child(div().flex_1().min_w_0().child(a)).child(div().flex_1().min_w_0().child(b)).child(div().flex_1().min_w_0().child(c))
}
fn opacity(d: Div, value: f32) -> Div { d.opacity(value) }
fn prog_label(v: i32) -> String {
    match v { -1 => "自动（cjpegli 默认渐进）".into(), 0 => "基线 (-p 0)".into(), 2 => "渐进 (-p 2)".into(), _ => v.to_string() }
}
fn gm_meta_label(v: &str) -> String { match v { "xmp" => "XMP hdrgm".into(), "both" => "两者".into(), _ => "ISO 21496-1".into() } }
fn png_opt_label(v: &str) -> String { match v { "off" => "关闭".into(), "default" => "default · -o 2".into(), "max" => "max · -o 4".into(), "zopfli15" => "zopfli 15".into(), "zopfli30" => "zopfli 30".into(), _ => v.to_string() } }

pub fn options_summary(o: &Options) -> String {
    format!("FFmpegPictureUI {} · {} → {} · {} · {}", APP_VERSION, o.mode, o.format, o.quality_label(), o.encoder_caption())
}

fn threads_hint(zh: bool, total: usize, concurrency: u32, threads: u32, adaptive: u32) -> String {
    if zh {
        format!("逻辑核心 {total} · 当前并发 {concurrency} → 自动模式每任务约 {adaptive} 线程；手动线程数 {threads}。")
    } else {
        format!("{total} logical cores · concurrency {concurrency} → about {adaptive} threads per job; manual {threads}.")
    }
}
