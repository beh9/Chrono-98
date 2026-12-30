mod app;
mod audio;
mod chart;
mod controller;
mod cyberpunk;
mod demo;
#[cfg(feature = "audio")]
mod game_audio;
mod macos_window;
mod model;
mod ruthless;
mod settings;
mod storage;
mod theme;
mod view;

use app::ChronoApp;

const APP_NAME: &str = "CHRONO-98";
const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon_256.png");

fn parse_demo_arg() -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--demo" {
            return args.next();
        }
    }
    None
}

fn main() -> eframe::Result<()> {
    let demo_mode = parse_demo_arg();
    let is_compact_demo = demo_mode.as_deref().is_some_and(|s| s.ends_with("compact"));

    let initial_size = if is_compact_demo {
        app::COMPACT_HUD_SIZE
    } else {
        app::FULL_WINDOW_SIZE
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(format!("{APP_NAME} — Focus Terminal"))
        .with_inner_size(initial_size)
        .with_min_inner_size(app::MIN_WINDOW_SIZE)
        .with_fullsize_content_view(true)
        .with_title_shown(false)
        .with_titlebar_shown(false);

    if is_compact_demo {
        viewport = viewport.with_resizable(false);
    }

    if let Ok(icon) = eframe::icon_data::from_png_bytes(APP_ICON_PNG) {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| Ok(Box::new(ChronoApp::new_with_demo(cc, demo_mode.as_deref())))),
    )
}

#[cfg(test)]
mod ui_tests;
