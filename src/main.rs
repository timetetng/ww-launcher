mod about;
mod app;
mod bezier;
mod clean;
mod cli;
mod components;
mod config_parse;
mod fonts;
mod format;
mod fsutil;
mod home;
mod icons;
mod install;
mod lock;
mod logging;
mod modal;
mod model;
mod motion;
mod onboarding;
mod onboarding_state;
mod open;
mod ops;
mod paths;
mod progress;
mod release;
mod render;
mod runtime;
mod settings;
mod stats;
mod theme;
mod transfer;
mod ui_assets;
mod wallpaper;
mod wallpaper_keys;

use gpui_kit::*;

use app::LauncherView;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        std::process::exit(i32::from(cli::run(args)));
    }
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            fonts::load_bundled_fonts(cx);
            gpui_kit::init(cx);
            gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Dark, None, cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    point(px(80.), px(60.)),
                    size(px(1200.), px(820.)),
                ))),
                window_min_size: Some(size(px(1020.), px(720.))),
                titlebar: None,
                app_id: Some("ww-launcher".into()),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                window.set_window_title("鸣潮 · 潮汐驾驶台");
                cx.new(|cx| LauncherView::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}
