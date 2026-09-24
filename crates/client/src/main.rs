#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

use client::settings::{Settings, ViewMode};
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
    let _ = ViewMode::Full;
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        // Restores the last window size and position where the window system allows it.
        persist_window: true,
        persistence_path: client::settings::config_dir().map(|d| d.join("window.ron")),
        ..Default::default()
    };
    eframe::run_native(
        "Pocket Chess",
        options,
        Box::new(move |cc| Ok(Box::new(client::EframeApp::new(cc, settings)))),
    )
}
