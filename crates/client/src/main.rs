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
    install_crash_log();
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
        write_crash_log(&format!("could not start the window: {e}"));
    }
    result
}

/// Release builds abort on panic and have no console on Windows, so a crash would look like
/// the window "just closing". Keep the reason in `crash.log` next to settings.json.
fn install_crash_log() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let bt = std::backtrace::Backtrace::force_capture();
        write_crash_log(&format!(
            "panic in thread '{}': {info}\n{bt}",
            thread.name().unwrap_or("?")
        ));
        default_hook(info);
    }));
}

fn write_crash_log(text: &str) {
    use std::io::Write;
    let Some(dir) = client::settings::config_dir() else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("crash.log"))
    {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(
            f,
            "--- pocket-chess {} (unix time {now})\n{text}\n",
            env!("CARGO_PKG_VERSION")
        );
    }
}
