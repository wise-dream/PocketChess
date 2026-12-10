//! Settings screen.

use super::widgets::{self, Kind};
use crate::app::{PocketApp, display_server};
use crate::i18n::{Lang, T, tr};
use crate::settings::{BoardTheme, HotkeyAction, KeyBinding, ThemePref, ViewMode, default_hotkeys};
use crate::theme::{SP_L, SP_M, SP_S, board_colors, palette};
use egui::{CornerRadius, Sense, Ui, vec2};
use egui_phosphor::regular as ph;

fn hotkey_label(a: HotkeyAction) -> T {
    match a {
        HotkeyAction::CycleMode => T::HkCycleMode,
        HotkeyAction::ModeFull => T::HkModeFull,
        HotkeyAction::ModeCompact => T::HkModeCompact,
        HotkeyAction::ModeMini => T::HkModeMini,
        HotkeyAction::AlwaysOnTop => T::HkAlwaysOnTop,
        HotkeyAction::FlipBoard => T::HkFlip,
        HotkeyAction::PrevMove => T::HkPrev,
        HotkeyAction::NextMove => T::HkNext,
        HotkeyAction::FirstMove => T::HkFirst,
        HotkeyAction::LastMove => T::HkLast,
        HotkeyAction::Back => T::HkBack,
    }
}

pub fn show(app: &mut PocketApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let p = palette(&ctx);
    widgets::heading(ui, app.t(T::SettingsTitle));
    ui.add_space(SP_M);
    let mut changed = false;

    // ---------------------------------------------------------------- profile
    widgets::section(ui, app.t(T::Profile));
    widgets::card(ui, |ui| {
        let w = ui.available_width();
        widgets::small(ui, app.t(T::YourName));
        ui.horizontal(|ui| {
            let mut n = std::mem::take(&mut app.ui.name_edit);
            widgets::text_input(
                ui,
                &mut n,
                tr(app.settings.language, T::YourName),
                (w - 110.0).max(100.0),
            );
            app.ui.name_edit = n;
            let dirty = app
                .store
                .me
                .as_ref()
                .is_some_and(|m| m.name != app.ui.name_edit.trim());
            if widgets::button_ex(
                ui,
                Kind::Secondary,
                None,
                app.t(T::Save),
                Some(100.0),
                dirty && app.is_connected(),
            )
            .clicked()
            {
                let n = app.ui.name_edit.clone();
                app.set_name(&n);
            }
        });
        ui.add_space(SP_S);
        if let Some(key) = app.settings.account_key.clone() {
            widgets::small(ui, app.t(T::ProfileKey));
            if app.ui.show_key {
                let shown = protocol::format_code(&key);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&shown).font(egui::FontId::monospace(14.0)),
                    )
                    .wrap(),
                );
                widgets::muted(ui, app.t(T::KeyWarning));
                ui.horizontal_wrapped(|ui| {
                    if widgets::button_ex(
                        ui,
                        Kind::Secondary,
                        Some(ph::COPY),
                        app.t(T::CopyKey),
                        None,
                        true,
                    )
                    .on_hover_text(app.t(T::Copied))
                    .clicked()
                    {
                        app.copy(&ctx, shown.clone());
                    }
                    if widgets::button_ex(
                        ui,
                        Kind::Ghost,
                        Some(ph::EYE_SLASH),
                        app.t(T::HideKey),
                        None,
                        true,
                    )
                    .clicked()
                    {
                        app.ui.show_key = false;
                    }
                    if widgets::button_ex(
                        ui,
                        Kind::Ghost,
                        Some(ph::ARROWS_CLOCKWISE),
                        app.t(T::RotateKey),
                        None,
                        app.is_connected(),
                    )
                    .clicked()
                    {
                        app.rotate_key();
                    }
                });
            } else if widgets::button_ex(
                ui,
                Kind::Secondary,
                Some(ph::KEY),
                app.t(T::ShowKey),
                None,
                true,
            )
            .clicked()
            {
                app.ui.show_key = true;
            }
        }
        ui.add_space(SP_S);
        if widgets::button_ex(
            ui,
            Kind::Ghost,
            Some(ph::SIGN_OUT),
            app.t(T::SignOut),
            None,
            true,
        )
        .clicked()
        {
            app.ui.confirm_signout = true;
        }
    });

    // ---------------------------------------------------------------- server
    ui.add_space(SP_L);
    widgets::section(ui, app.t(T::Server));
    widgets::card(ui, |ui| {
        let w = ui.available_width();
        // The button gets the width of its label; on narrow windows it shrinks to the icon.
        let label = app.t(T::Reconnect);
        let label_w = ui
            .painter()
            .layout_no_wrap(
                label.to_string(),
                crate::theme::font(crate::theme::FS_BODY),
                egui::Color32::WHITE,
            )
            .size()
            .x;
        let btn_w =
            (label_w + 24.0 + 2.0 * crate::theme::SP_M).min((w * 0.4).max(crate::theme::CONTROL_H));
        ui.horizontal(|ui| {
            let mut s = std::mem::take(&mut app.ui.server_edit);
            let r = widgets::text_input(
                ui,
                &mut s,
                app.t(T::ServerHint),
                (w - btn_w - 10.0).max(100.0),
            );
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            app.ui.server_edit = s;
            if widgets::button_ex(
                ui,
                Kind::Secondary,
                Some(ph::PLUGS_CONNECTED),
                label,
                Some(btn_w),
                true,
            )
            .on_hover_text(label)
            .clicked()
                || enter
            {
                let s = app.ui.server_edit.clone();
                app.change_server(&s);
            }
        });
        ui.horizontal(|ui| {
            widgets::dot(ui, super::conn_color(app, p), 8.0);
            widgets::small(
                ui,
                &format!(
                    "{} · {}",
                    super::conn_text(app),
                    display_server(&app.settings.server_url)
                ),
            );
        });
    });

    // ---------------------------------------------------------------- appearance
    ui.add_space(SP_L);
    widgets::section(ui, app.t(T::Appearance));
    widgets::card(ui, |ui| {
        let w = ui.available_width();
        widgets::small(ui, app.t(T::Theme));
        let mut t = app.settings.theme;
        changed |= widgets::segmented(
            ui,
            &mut t,
            &[
                (ThemePref::System, app.t(T::ThemeSystem)),
                (ThemePref::Light, app.t(T::ThemeLight)),
                (ThemePref::Dark, app.t(T::ThemeDark)),
            ],
            w,
        );
        app.settings.theme = t;
        ui.add_space(SP_S);
        widgets::small(ui, app.t(T::Language));
        let mut l = app.settings.language;
        changed |= widgets::segmented(
            ui,
            &mut l,
            &[
                (Lang::En, Lang::En.native_name()),
                (Lang::Ru, Lang::Ru.native_name()),
            ],
            w,
        );
        app.settings.language = l;
        ui.add_space(SP_S);
        widgets::small(ui, app.t(T::BoardColors));
        ui.horizontal_wrapped(|ui| {
            for bt in BoardTheme::ALL {
                let label = app.t(match bt {
                    BoardTheme::Walnut => T::BoardWalnut,
                    BoardTheme::Forest => T::BoardForest,
                    BoardTheme::Ocean => T::BoardOcean,
                    BoardTheme::Slate => T::BoardSlate,
                });
                if board_swatch(ui, bt, label, app.settings.board_theme == bt) {
                    app.settings.board_theme = bt;
                    changed = true;
                }
            }
        });
        ui.add_space(SP_S);
        changed |= widgets::toggle(
            ui,
            &mut app.settings.show_coords,
            tr(app.settings.language, T::ShowCoords),
        );
        changed |= widgets::toggle(
            ui,
            &mut app.settings.show_legal,
            tr(app.settings.language, T::ShowLegal),
        );
        changed |= widgets::toggle(
            ui,
            &mut app.settings.show_last_move,
            tr(app.settings.language, T::ShowLastMove),
        );
        changed |= widgets::toggle(
            ui,
            &mut app.settings.animations,
            tr(app.settings.language, T::Animations),
        );
        changed |= widgets::toggle(
            ui,
            &mut app.settings.confirm_resign,
            tr(app.settings.language, T::ConfirmResignSetting),
        );
        changed |= widgets::toggle(
            ui,
            &mut app.settings.premoves,
            tr(app.settings.language, T::PremovesSetting),
        );
        let hint = if crate::MOBILE {
            T::BoardDrawingHintMobile
        } else {
            T::BoardDrawingHint
        };
        ui.label(
            egui::RichText::new(tr(app.settings.language, hint))
                .color(palette(ui.ctx()).muted)
                .font(crate::theme::font(crate::theme::FS_SMALL)),
        );
    });

    // Sound, notifications, window and hotkeys exist only in the desktop build.
    if !crate::MOBILE {
        // ---------------------------------------------------------------- sound & notifications
        ui.add_space(SP_L);
        widgets::section(ui, app.t(T::SoundAndNotifications));
        widgets::card(ui, |ui| {
            let l = app.settings.language;
            changed |= widgets::toggle(ui, &mut app.settings.sound, tr(l, T::Sounds));
            ui.horizontal(|ui| {
                let label = ui.label(tr(l, T::Volume));
                let w = (ui.available_width() - 60.0).max(60.0);
                ui.spacing_mut().slider_width = w;
                let r = ui
                    .add_enabled(
                        app.settings.sound,
                        egui::Slider::new(&mut app.settings.volume, 0.0..=1.0).show_value(false),
                    )
                    .labelled_by(label.id);
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    app.play(crate::sound::Sfx::Move);
                }
                changed |= r.changed();
            });
            changed |=
                widgets::toggle(ui, &mut app.settings.notifications, tr(l, T::Notifications));
            changed |= widgets::toggle(ui, &mut app.settings.flash_taskbar, tr(l, T::FlashTaskbar));
            changed |=
                widgets::toggle(ui, &mut app.settings.do_not_disturb, tr(l, T::DoNotDisturb));
            widgets::small(ui, tr(l, T::DndHint));
            ui.add_space(SP_S);
            if widgets::button_ex(
                ui,
                Kind::Secondary,
                Some(ph::BELL_RINGING),
                tr(l, T::TestNotification),
                None,
                true,
            )
            .clicked()
            {
                crate::notify::show("Pocket Chess", tr(l, T::TestNotificationBody));
                app.play(crate::sound::Sfx::Notify);
            }
        });

        // ---------------------------------------------------------------- window
        ui.add_space(SP_L);
        widgets::section(ui, app.t(T::Window));
        widgets::card(ui, |ui| {
            let w = ui.available_width();
            let l = app.settings.language;
            widgets::small(ui, tr(l, T::ViewModeLabel));
            let mut m = app.settings.view_mode;
            if widgets::segmented(
                ui,
                &mut m,
                &[
                    (ViewMode::Full, tr(l, T::ViewFull)),
                    (ViewMode::Compact, tr(l, T::ViewCompact)),
                    (ViewMode::Mini, tr(l, T::ViewMini)),
                ],
                w,
            ) {
                app.set_view_mode(&ctx, m);
            }
            ui.add_space(SP_S);
            if app.can_pin() {
                let mut top = app.settings.always_on_top;
                if widgets::toggle(ui, &mut top, tr(l, T::AlwaysOnTop)) {
                    app.toggle_on_top();
                }
            } else {
                let mut off = false;
                ui.add_enabled_ui(false, |ui| {
                    widgets::toggle(ui, &mut off, tr(l, T::AlwaysOnTop))
                });
                widgets::small(ui, tr(l, T::OnTopUnsupported));
            }
            let tray_ok = app.tray_supported && app.can_hide();
            if tray_ok {
                changed |=
                    widgets::toggle(ui, &mut app.settings.close_to_tray, tr(l, T::CloseToTray));
            } else {
                let mut off = false;
                ui.add_enabled_ui(false, |ui| {
                    widgets::toggle(ui, &mut off, tr(l, T::CloseToTray))
                });
                widgets::small(
                    ui,
                    if app.tray_supported {
                        tr(l, T::HideUnsupported)
                    } else {
                        tr(l, T::TrayUnavailable)
                    },
                );
            }
        });

        // ---------------------------------------------------------------- hotkeys
        ui.add_space(SP_L);
        widgets::section(ui, app.t(T::Hotkeys));
        widgets::card(ui, |ui| {
            let l = app.settings.language;
            // Capture a key for the action being rebound.
            if let Some(action) = app.ui.capture_hotkey {
                let captured = ui.input(|i| {
                    i.events.iter().find_map(|e| match e {
                        egui::Event::Key {
                            key,
                            pressed: true,
                            modifiers,
                            ..
                        } => Some((*key, *modifiers)),
                        _ => None,
                    })
                });
                if let Some((key, m)) = captured {
                    if key != egui::Key::Escape || m.any() {
                        app.settings.hotkeys.insert(
                            action,
                            KeyBinding::new(key.name(), m.command, m.shift, m.alt),
                        );
                        changed = true;
                    }
                    app.ui.capture_hotkey = None;
                }
            }
            for a in HotkeyAction::ALL {
                ui.horizontal(|ui| {
                    let label = tr(l, hotkey_label(a));
                    let bw = 130.0;
                    let tw = (ui.available_width() - bw - SP_S).max(40.0);
                    let (r, _) = ui.allocate_exact_size(vec2(tw, 30.0), Sense::hover());
                    let text =
                        widgets::elide(ui, label, crate::theme::font(crate::theme::FS_BODY), tw);
                    ui.painter().text(
                        egui::pos2(r.left(), r.center().y),
                        egui::Align2::LEFT_CENTER,
                        text,
                        crate::theme::font(crate::theme::FS_BODY),
                        p.text,
                    );
                    let capturing = app.ui.capture_hotkey == Some(a);
                    let key_label = if capturing {
                        tr(l, T::PressKey).to_string()
                    } else {
                        app.settings
                            .hotkeys
                            .get(&a)
                            .map(|k| k.label())
                            .unwrap_or_default()
                    };
                    let kind = if capturing {
                        Kind::Primary
                    } else {
                        Kind::Secondary
                    };
                    if widgets::button_ex(ui, kind, None, &key_label, Some(bw), true).clicked() {
                        app.ui.capture_hotkey = if capturing { None } else { Some(a) };
                    }
                });
            }
            ui.add_space(SP_S);
            if widgets::button_ex(
                ui,
                Kind::Ghost,
                Some(ph::ARROW_COUNTER_CLOCKWISE),
                tr(l, T::ResetDefaults),
                None,
                true,
            )
            .clicked()
            {
                app.settings.hotkeys = default_hotkeys();
                changed = true;
            }
        });
    }

    // ---------------------------------------------------------------- about
    ui.add_space(SP_L);
    widgets::section(ui, app.t(T::About));
    widgets::card(ui, |ui| {
        ui.label(
            egui::RichText::new(format!("Pocket Chess {}", env!("CARGO_PKG_VERSION"))).strong(),
        );
        widgets::small(
            ui,
            "MIT OR Apache-2.0 · Pieces: Colin M. L. Burnett (BSD) · Font: Inter (OFL) · Icons: Phosphor (MIT)",
        );
    });

    if changed {
        app.mark_settings_dirty();
    }
}

fn board_swatch(ui: &mut Ui, t: BoardTheme, label: &str, selected: bool) -> bool {
    let p = palette(ui.ctx());
    let c = board_colors(t);
    let (r, resp) = ui.allocate_exact_size(vec2(76.0, 64.0), Sense::click());
    let sq = 12.0;
    let board = egui::Rect::from_min_size(
        egui::pos2(r.center().x - 2.0 * sq, r.top() + 6.0),
        vec2(4.0 * sq, 2.0 * sq + 8.0),
    );
    for i in 0..4 {
        for j in 0..3 {
            let col = if (i + j) % 2 == 0 { c.light } else { c.dark };
            let cell = egui::Rect::from_min_size(
                egui::pos2(
                    board.left() + i as f32 * sq,
                    board.top() + j as f32 * (sq * 0.7),
                ),
                vec2(sq, sq * 0.7),
            );
            ui.painter().rect_filled(cell, CornerRadius::ZERO, col);
        }
    }
    let frame = egui::Rect::from_min_max(
        board.min,
        egui::pos2(board.right(), board.top() + 3.0 * sq * 0.7),
    );
    ui.painter().rect_stroke(
        frame.expand(2.0),
        CornerRadius::same(3),
        egui::Stroke::new(
            if selected { 2.0 } else { 1.0 },
            if selected { p.accent } else { p.border },
        ),
        egui::StrokeKind::Outside,
    );
    ui.painter().text(
        egui::pos2(r.center().x, r.bottom() - 10.0),
        egui::Align2::CENTER_CENTER,
        label,
        if selected {
            crate::theme::font_bold(crate::theme::FS_SMALL)
        } else {
            crate::theme::font(crate::theme::FS_SMALL)
        },
        if selected { p.accent } else { p.muted },
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
