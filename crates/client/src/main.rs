#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

use client::settings::Settings;
use tracing_subscriber::EnvFilter;

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("warn,client=info")),
        )
        .init();
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("pocket-chess {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    client::install_crash_log();
    let settings = Settings::load();
    let size = settings.sizes.get(settings.view_mode);
    let icon = egui::IconData {
        rgba: client::pieces::app_icon_rgba(128),
        width: 128,
        height: 128,
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Pocket Chess")
        .with_app_id("pocket-chess")
        .with_inner_size(size)
        .with_min_inner_size([260.0, 300.0])
        .with_icon(icon);
    if settings.always_on_top {
        viewport = viewport.with_always_on_top();
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        // Restores the last window size and position where the window system allows it.
        persist_window: true,
        persistence_path: client::settings::config_dir().map(|d| d.join("window.ron")),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Pocket Chess",
        options,
        Box::new(move |cc| Ok(Box::new(client::EframeApp::new(cc, settings)))),
    );
    if let Err(e) = &result {
        // E.g. no usable OpenGL driver: without a console window this would be invisible.
        client::write_crash_log(&format!("could not start the window: {e}"));
    }
    result
}
