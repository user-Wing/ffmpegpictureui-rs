#![windows_subsystem = "windows"]

use gpui::{
    App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};
use gpui_component::{Root, Theme, ThemeMode};
use ffmpegpictureui_rs::{settings, ui};

fn main() {
    gpui_platform::application()
        .with_assets(gpui_kit_assets::Assets)
        .run(|cx: &mut App| {
            gpui_component::init(cx);
            let saved = settings::Settings::load();
            Theme::change(if saved.light() { ThemeMode::Light } else { ThemeMode::Dark }, None, cx);
            let theme = Theme::global_mut(cx);
            theme.font_family = "Microsoft YaHei UI".into();

            let bounds = Bounds::centered(None, size(px(saved.window_w), px(saved.window_h)), cx);
            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("FFmpegPictureUI · GPUI".into()),
                    ..gpui_component::TitleBar::title_bar_options()
                }),
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(1120.), px(700.))),
                ..gpui_component::TitleBar::window_options()
            };
            cx.open_window(options, |window, cx| {
                let app = cx.new(|cx| ui::PictureUi::new(saved, window, cx));
                window.defer(cx, |window, _| window.activate_window());
                cx.new(|cx| Root::new(app, window, cx))
            })
            .detach_and_log_err(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit()
                }
            })
            .detach();
            cx.activate(true);
        });
}
