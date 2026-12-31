use super::widgets::*;
use super::*;
use crate::metadata as meta_service;

impl PictureUi {
    pub fn open_metadata_for(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.meta_file = Some(path);
        self.page = Page::Metadata;
        self.meta_values.clear();
        self.meta_loaded.clear();
        self.set_all_meta_inputs(HashMap::new(), window, cx);
        self.load_metadata_for_selected(window, cx);
    }

    pub fn set_all_meta_inputs(&mut self, values: HashMap<String, String>, window: &mut Window, cx: &mut Context<Self>) {
        for (label, tag, _) in meta_service::FIELDS {
            let v = values.get(*label).cloned().unwrap_or_default();
            if let Some(input) = self.meta_inputs.get(tag) {
                input.update(cx, |state, cx| state.set_value(v, window, cx));
            }
        }
    }

    pub fn load_metadata_for_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.meta_file.clone() else {
            self.meta_status = self.t("请先选择文件", "Choose a file first").into();
            cx.notify();
            return;
        };
        let settings = self.settings.clone();
        self.meta_loading = true;
        self.meta_status = self.t("正在读取元数据…", "Reading metadata…").into();
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move { meta_service::read_metadata(&settings, &path) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.meta_loading = false;
                match result {
                    Ok(map) => {
                        this.meta_loaded = map.clone();
                        this.meta_values = map.clone();
                        this.set_all_meta_inputs(map.clone(), window, cx);
                        let n = map.values().filter(|v| !v.is_empty()).count();
                        this.meta_status = format!("{} {n} / {}", this.t("已读取字段", "Fields read"), meta_service::FIELDS.len());
                        cx.notify();
                    }
                    Err(e) => { this.meta_status = e; cx.notify(); }
                }
            });
        })
        .detach();
    }

    fn apply_metadata(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.meta_file.clone() else { return };
        let settings = self.settings.clone();
        let values = self.meta_values.clone();
        let original = self.meta_loaded.clone();
        self.meta_status = self.t("正在写入元数据…", "Writing metadata…").into();
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move { meta_service::write_metadata(&settings, &path, &values, &original) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(msg) => {
                        this.meta_loaded = this.meta_values.clone();
                        this.meta_status = format!("{}：{}", this.t("已应用", "Applied"), msg.lines().last().unwrap_or("OK"));
                    }
                    Err(e) => this.meta_status = e,
                }
                let _ = window;
                cx.notify();
            });
        })
        .detach();
    }

    fn undo_metadata(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.meta_loaded.is_empty() {
            self.meta_status = self.t("没有可撤销的已读取数据", "Nothing to undo: no loaded metadata").into();
            cx.notify();
            return;
        }
        self.meta_values = self.meta_loaded.clone();
        self.set_all_meta_inputs(self.meta_loaded.clone(), window, cx);
        self.meta_status = self.t("已撤销未应用的修改", "Reverted unsaved edits").into();
        cx.notify();
    }

    fn clear_meta_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.meta_values.clear();
        self.set_all_meta_inputs(HashMap::new(), window, cx);
        self.meta_status = self.t("已清空界面字段；点击「应用修改」后写入空值（删除这些标签）", "Cleared editor fields; press Apply to clear these tags in the file").into();
        cx.notify();
    }

    fn embed_icc_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.meta_file.clone() else { return };
        let dialog = rfd::AsyncFileDialog::new().set_title(self.t("选择 ICC 配置文件", "Choose ICC profile")).add_filter("ICC", &["icc", "icm"]);
        dialogs::file(dialog, window, cx, move |this, icc, _, cx| {
            let settings = this.settings.clone();
            this.meta_status = this.t("正在嵌入 ICC…", "Embedding ICC…").into();
            cx.spawn(async move |this, cx| {
                let result = cx.background_executor().spawn(async move { meta_service::embed_icc(&settings, &path, &icc) }).await;
                let _ = this.update(cx, |this, cx| {
                    this.meta_status = match result { Ok(msg) => format!("{}：{}", this.t("ICC 已嵌入", "ICC embedded"), msg.lines().last().unwrap_or("OK")), Err(e) => e };
                    cx.notify();
                });
            }).detach();
        });
    }

    pub fn metadata_page(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = self.pal();
        let zh = !self.settings.is_english();
        let exif_ok = meta_service::exiftool(&self.settings).is_some();
        let header = row().flex_shrink_0().px(px(22.)).pt(px(16.)).pb(px(12.)).gap(px(8.))
            .child(section_title(if zh { "元数据编辑" } else { "Metadata editor" },
                if zh { "95 个字段 · 9 大分类 · 基于 ExifTool；直接写入选中的文件，建议在副本上操作" } else { "95 fields · 9 categories · ExifTool; writes to the selected file, use copies" }, p))
            .child(div().flex_1())
            .child(if exif_ok { badge("ExifTool ✓", p.success, p.chip) } else { badge("ExifTool ✕", p.danger, p.chip) })
            .child(self.btn("meta-choose", self.t("选择文件…", "Choose file…"), BtnKind::Secondary, true, cx, |s, w, cx| {
                let dialog = rfd::AsyncFileDialog::new().set_title(s.t("选择要编辑元数据的文件", "Choose a file to edit"));
                dialogs::file(dialog, w, cx, |this, path, window, cx| this.open_metadata_for(path, window, cx));
            }));

        let Some(file) = self.meta_file.clone() else {
            return col().size_full().child(header).child(
                div().flex().flex_1().min_h_0().px(px(22.)).pb(px(22.))
                    .child(card(p).size_full().flex().items_center().justify_center().child(
                        col().items_center().gap(px(10.)).child(div().size(px(58.)).rounded(px(16.)).bg(rgb(p.card_hi)).border_1().border_color(rgb(p.border_hi)).flex().items_center().justify_center().text_color(rgb(p.accent)).text_size(px(24.)).child("▤"))
                            .child(bold(self.t("选择一张图片或视频来编辑元数据", "Choose an image or video to edit metadata"), p.text, 16.))
                            .child(hint(self.t("也可以把文件从资源管理器拖到本页", "Or drop a file onto this page"), p))
                            .child(self.btn("meta-choose-empty", self.t("选择文件…", "Choose file…"), BtnKind::Primary, true, cx, |s, w, cx| {
                                let dialog = rfd::AsyncFileDialog::new().set_title("选择文件");
                                dialogs::file(dialog, w, cx, |this, path, window, cx| this.open_metadata_for(path, window, cx));
                            })),
                    )),
            );
        };

        let search = self.input_value("meta_search", cx).to_lowercase();
        let status_color = if self.meta_status.contains("失败") || self.meta_status.contains("未找到") || self.meta_status.contains("错误") { p.danger } else if self.meta_loading { p.accent } else { p.sub };
        let info_card = card(p).flex_shrink_0().p(px(14.)).gap(px(10.))
            .child(row().gap(px(10.))
                .child(div().size(px(36.)).rounded(px(9.)).bg(rgb(p.card_hi)).flex().items_center().justify_center().text_color(rgb(p.accent)).text_size(px(17.)).child("▤"))
                .child(col().flex_1().min_w_0().gap(px(1.))
                    .child(div().min_w_0().truncate().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(p.text)).child(file.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()))
                    .child(div().min_w_0().truncate().text_size(px(11.)).text_color(rgb(p.faint)).child(file.to_string_lossy().to_string())))
                .child(self.btn("meta-reload", self.t("重新读取", "Reload"), BtnKind::Secondary, exif_ok && !self.meta_loading, cx, |s, w, cx| s.load_metadata_for_selected(w, cx)))
                .child(self.btn("meta-apply", self.t("应用修改", "Apply changes"), BtnKind::Primary, exif_ok, cx, |s, w, cx| s.apply_metadata(w, cx)))
                .child(self.btn("meta-undo", self.t("撤销修改", "Revert"), BtnKind::Ghost, exif_ok, cx, |s, w, cx| s.undo_metadata(w, cx)))
                .child(self.btn("meta-clear", self.t("清空字段", "Clear fields"), BtnKind::Ghost, exif_ok, cx, |s, w, cx| s.clear_meta_fields(w, cx)))
                .child(self.btn("meta-icc", self.t("嵌入 ICC…", "Embed ICC…"), BtnKind::Secondary, exif_ok, cx, |s, w, cx| s.embed_icc_dialog(w, cx))))
            .child(row().gap(px(8.)).child(dot(status_color, 6.)).child(div().flex_1().min_w_0().truncate().text_size(px(11.5)).text_color(rgb(status_color)).child(if self.meta_status.is_empty() { self.t("尚未读取", "Not loaded").into() } else { self.meta_status.clone() })));

        // category list
        let mut cats = col().gap(px(3.)).p(px(8.));
        let mut counts = [0usize; 9];
        for (label, _, cat) in meta_service::FIELDS {
            if self.meta_values.get(*label).is_some_and(|v| !v.is_empty()) { counts[*cat] += 1; }
        }
        for (i, name) in meta_service::CATEGORIES.iter().enumerate() {
            let total = meta_service::FIELDS.iter().filter(|(_, _, c)| *c == i).count();
            let active = self.meta_category == i;
            cats = cats.child(
                div().id(SharedString::from(format!("meta-cat-{i}"))).flex().flex_row().items_center().gap(px(8.)).h(px(38.)).px(px(10.)).rounded(px(8.)).cursor_pointer()
                    .when(active, |d| d.bg(rgb(p.accent_soft)).text_color(rgb(p.accent)))
                    .when(!active, |d| d.text_color(rgb(p.sub)).hover(|s| s.bg(rgb(p.card_hi)).text_color(rgb(p.text))))
                    .child(div().flex_1().text_size(px(12.5)).font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }).child(*name))
                    .child(micro(format!("{}/{}", counts[i], total), p))
                    .on_click(cx.listener(move |this, _, _, cx| { this.meta_category = i; this.meta_scroll.set_offset(Default::default()); cx.notify(); })),
            );
        }
        let cat_panel = card(p).w(px(190.)).flex_shrink_0().h_full()
            .child(row().flex_shrink_0().px(px(14.)).h(px(40.)).border_b_1().border_color(rgb(p.border)).child(bold(self.t("分类", "Categories"), p.text, 12.5)))
            .child(self.scroll_area("meta-cat-scroll", &self.format_scroll, cats));

        // fields panel
        let mut fields_col = col().gap(px(2.)).p(px(14.));
        let mut shown = 0usize;
        for (label, tag, cat) in meta_service::FIELDS {
            if search.is_empty() && *cat != self.meta_category { continue; }
            if !search.is_empty() && !label.to_lowercase().contains(&search) && !tag.to_lowercase().contains(&search) { continue; }
            shown += 1;
            let value = self.meta_values.get(*label).cloned().unwrap_or_default();
            let input = self.meta_inputs.get(tag).cloned();
            let mut field = row().gap(px(12.)).items_center().py(px(3.))
                .child(dot(if value.is_empty() { p.border } else { p.accent }, 5.))
                .child(div().w(px(170.)).flex_shrink_0().flex().flex_col().gap(px(0.))
                    .child(div().text_size(px(12.)).text_color(rgb(p.text)).child(*label))
                    .child(micro(format!("{tag} · {}", meta_service::CATEGORIES[*cat]), p)));
            if let Some(input) = input {
                field = field.child(self.field_surface(&input, cx));
            }
            fields_col = fields_col.child(field);
        }
        if shown == 0 {
            fields_col = fields_col.child(div().py(px(40.)).flex().justify_center().child(hint(self.t("没有匹配的字段", "No matching fields"), p)));
        }
        let fields_panel = card(p).flex_1().min_w_0().h_full()
            .child(row().flex_shrink_0().gap(px(10.)).px(px(14.)).h(px(40.)).border_b_1().border_color(rgb(p.border))
                .child(bold(if search.is_empty() { meta_service::CATEGORIES[self.meta_category] } else { self.t("搜索结果", "Search results") }, p.text, 12.5))
                .child(micro(format!("{shown} {}", self.t("个字段", "fields")), p))
                .child(div().flex_1())
                .child(div().w(px(220.)).child(self.field_surface(&self.inputs["meta_search"], cx))))
            .child(self.scroll_area("meta-fields-scroll", &self.meta_scroll, fields_col));

        col().size_full().child(header)
            .child(div().flex().flex_col().flex_1().min_h_0().gap(px(10.)).px(px(22.)).pb(px(16.))
                .child(info_card)
                .child(div().flex().flex_row().flex_1().min_h_0().gap(px(12.)).child(cat_panel).child(fields_panel)))
    }
}
