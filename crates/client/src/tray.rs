//! System tray icon (Windows, macOS, Linux via StatusNotifierItem/KSNI).
//! If the desktop has no tray, creation fails and the app simply runs without it.

use std::sync::mpsc;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Quit,
}

pub struct Tray {
    _icon: TrayIcon,
    show_id: tray_icon::menu::MenuId,
    quit_id: tray_icon::menu::MenuId,
    rx: mpsc::Receiver<TrayMsg>,
    show_item: MenuItem,
    quit_item: MenuItem,
}

enum TrayMsg {
    Menu(tray_icon::menu::MenuId),
    Click,
}

impl Tray {
    pub fn new(ctx: &egui::Context, show_label: &str, quit_label: &str) -> Option<Tray> {
        let rgba = crate::pieces::app_icon_rgba(64);
        let icon = Icon::from_rgba(rgba, 64, 64).ok()?;
        let show_item = MenuItem::new(show_label, true, None);
        let quit_item = MenuItem::new(quit_label, true, None);
        let menu = Menu::new();
        menu.append(&show_item).ok()?;
        menu.append(&quit_item).ok()?;
        let icon = match TrayIconBuilder::new()
            .with_tooltip("Pocket Chess")
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .build()
        {
            Ok(i) => i,
            Err(e) => {
                tracing::info!("system tray unavailable: {e}");
                return None;
            }
        };
        let (tx, rx) = mpsc::channel();
        let c1 = ctx.clone();
        let tx1 = tx.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            let _ = tx1.send(TrayMsg::Menu(e.id));
            c1.request_repaint();
        })));
        let c2 = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if matches!(
                e,
                TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Left,
                    button_state: tray_icon::MouseButtonState::Up,
                    ..
                } | TrayIconEvent::DoubleClick { .. }
            ) {
                let _ = tx.send(TrayMsg::Click);
                c2.request_repaint();
            }
        }));
        Some(Tray {
            show_id: show_item.id().clone(),
            quit_id: quit_item.id().clone(),
            _icon: icon,
            rx,
            show_item,
            quit_item,
        })
    }

    pub fn set_labels(&self, show: &str, quit: &str) {
        self.show_item.set_text(show);
        self.quit_item.set_text(quit);
    }

    pub fn poll(&self) -> Vec<TrayAction> {
        self.rx
            .try_iter()
            .filter_map(|m| match m {
                TrayMsg::Click => Some(TrayAction::Show),
                TrayMsg::Menu(id) if id == self.show_id => Some(TrayAction::Show),
                TrayMsg::Menu(id) if id == self.quit_id => Some(TrayAction::Quit),
                TrayMsg::Menu(_) => None,
            })
            .collect()
    }
}
