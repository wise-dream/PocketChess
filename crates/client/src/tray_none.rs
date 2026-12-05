//! Android has no system tray; this stub keeps the app code platform-neutral.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Quit,
}

pub enum Tray {}

impl Tray {
    pub fn new(_ctx: &egui::Context, _show_label: &str, _quit_label: &str) -> Option<Tray> {
        None
    }
    pub fn set_labels(&self, _show: &str, _quit: &str) {
        match *self {}
    }
    pub fn poll(&self) -> Vec<TrayAction> {
        match *self {}
    }
}
