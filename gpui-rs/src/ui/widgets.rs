use gpui::prelude::*;
use gpui::{Div, SharedString, div, px, rgb};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: u32,
    pub nav: u32,
    pub panel: u32,
    pub card: u32,
    pub card_hi: u32,
    pub field: u32,
    pub border: u32,
    pub border_hi: u32,
    pub text: u32,
    pub sub: u32,
    pub faint: u32,
    pub accent: u32,
    pub accent_soft: u32,
    pub success: u32,
    pub warn: u32,
    pub danger: u32,
    pub selection: u32,
    pub on_accent: u32,
    pub chip: u32,
    pub light: bool,
}

impl Palette {
    pub const DARK: Palette = Palette {
        bg: 0x111318,
        nav: 0x181c23,
        panel: 0x14171d,
        card: 0x1b2029,
        card_hi: 0x222936,
        field: 0x101319,
        border: 0x2a323f,
        border_hi: 0x3b4657,
        text: 0xe8ecf2,
        sub: 0x9aa5b4,
        faint: 0x667182,
        accent: 0x5b9dff,
        accent_soft: 0x1d3150,
        success: 0x63d28b,
        warn: 0xf0b35e,
        danger: 0xff7373,
        selection: 0x1f2d44,
        on_accent: 0xffffff,
        chip: 0x27303d,
        light: false,
    };
    pub const LIGHT: Palette = Palette {
        bg: 0xf1f4f8,
        nav: 0xffffff,
        panel: 0xf5f7fa,
        card: 0xffffff,
        card_hi: 0xf0f3f8,
        field: 0xffffff,
        border: 0xdde3eb,
        border_hi: 0xc2cbd7,
        text: 0x1b2430,
        sub: 0x5b6778,
        faint: 0x8d98a8,
        accent: 0x2563eb,
        accent_soft: 0xdbe8ff,
        success: 0x17803d,
        warn: 0xb25e00,
        danger: 0xc0392b,
        selection: 0xe7f0ff,
        on_accent: 0xffffff,
        chip: 0xe9edf3,
        light: true,
    };
    pub fn of(light: bool) -> Self {
        if light { Self::LIGHT } else { Self::DARK }
    }
}

pub fn row() -> Div { div().flex().flex_row().items_center().min_w_0() }
pub fn col() -> Div { div().flex().flex_col().min_w_0().min_h_0() }
pub fn fill() -> Div { div().flex().flex_col().flex_1().min_w_0().min_h_0() }
pub fn text(s: impl Into<SharedString>, color: u32, size: f32) -> Div {
    div().text_color(rgb(color)).text_size(px(size)).line_height(px(size * 1.45)).child(s.into())
}
pub fn bold(s: impl Into<SharedString>, color: u32, size: f32) -> Div {
    text(s, color, size).font_weight(gpui::FontWeight::SEMIBOLD)
}
pub fn mono(s: impl Into<SharedString>, color: u32, size: f32) -> Div {
    text(s, color, size).font_family("Cascadia Mono")
}
pub fn hint(s: impl Into<SharedString>, p: Palette) -> Div {
    text(s, p.sub, 12.).line_height(px(18.))
}
pub fn micro(s: impl Into<SharedString>, p: Palette) -> Div {
    text(s, p.faint, 11.).line_height(px(16.))
}
pub fn divider(p: Palette) -> Div {
    div().h(px(1.)).w_full().flex_shrink_0().bg(rgb(p.border))
}
pub fn dot(color: u32, size: f32) -> Div {
    div().w(px(size)).h(px(size)).rounded_full().bg(rgb(color)).flex_shrink_0()
}
pub fn badge(label: impl Into<SharedString>, fg: u32, bg: u32) -> Div {
    div().px(px(7.)).py(px(2.)).rounded(px(5.)).bg(rgb(bg)).text_color(rgb(fg)).text_size(px(11.)).line_height(px(16.)).child(label.into())
}
pub fn card(p: Palette) -> Div {
    div().flex().flex_col().bg(rgb(p.card)).rounded(px(12.)).border_1().border_color(rgb(p.border)).overflow_hidden()
}
pub fn section_title(title: impl Into<SharedString>, subtitle: impl Into<SharedString>, p: Palette) -> Div {
    col().gap(px(2.)).child(bold(title, p.text, 21.)).child(text(subtitle, p.sub, 12.5))
}
