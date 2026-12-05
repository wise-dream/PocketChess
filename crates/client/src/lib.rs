//! Pocket Chess client (desktop and Android).

pub mod app;
pub mod board;
pub mod clipboard;
pub mod i18n;
pub mod net;
pub mod notify;
pub mod pieces;
pub mod platform;
pub mod settings;
pub mod sound;
pub mod store;
pub mod theme;
#[cfg(not(target_os = "android"))]
pub mod tray;
#[cfg(target_os = "android")]
#[path = "tray_none.rs"]
pub mod tray;
pub mod ui;

/// Phone build: one full-screen window, touch input, no tray/hotkeys/window modes.
pub const MOBILE: bool = cfg!(target_os = "android");

/// Release builds abort on panic (and have no console on Windows or Android), so a crash would
/// look like the app "just closing". Keep the reason in `crash.log` next to settings.json.
pub fn install_crash_log() {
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

pub fn write_crash_log(text: &str) {
    use std::io::Write;
    tracing::error!("{text}");
    let Some(dir) = settings::config_dir() else {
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

pub use app::PocketApp;

/// eframe adapter.
pub struct EframeApp {
    pub app: PocketApp,
    tray_init: bool,
}

impl EframeApp {
    pub fn new(cc: &eframe::CreationContext<'_>, settings: settings::Settings) -> EframeApp {
        let wayland = is_wayland(cc);
        let app = PocketApp::new(&cc.egui_ctx, settings, true, wayland);
        EframeApp {
            app,
            tray_init: false,
        }
    }
}

fn is_wayland(cc: &eframe::CreationContext<'_>) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    matches!(
        cc.window_handle().map(|h| h.as_raw()),
        Ok(RawWindowHandle::Wayland(_))
    )
}

impl eframe::App for EframeApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.tray_init {
            // Created after the event loop started (required on macOS).
            self.tray_init = true;
            self.app.init_tray(ctx);
        }
        self.app.logic(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        ui::root(&mut self.app, ui);
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        self.app.save_settings_now();
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.app.save_settings_now();
    }
}
