//! Pocket Chess desktop client.

pub mod app;
pub mod board;
pub mod i18n;
pub mod net;
pub mod notify;
pub mod pieces;
pub mod settings;
pub mod sound;
pub mod store;
pub mod theme;
pub mod tray;
pub mod ui;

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
