//! Room list (public lobby + my rooms) and the create-room form.

use super::chip;
use super::widgets::{self, Kind};
use crate::app::{PocketApp, Screen, TC_PRESETS, TcChoice};
use crate::i18n::{T, fmt};
use crate::theme::{CONTROL_H, FS_BODY, FS_SMALL, SP_L, SP_M, SP_S, font, font_bold, palette};
use egui::{Align2, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as ph;
use protocol::{ColorPref, RoomInfo, Visibility};

pub fn room_summary(app: &PocketApp, r: &RoomInfo) -> String {
    let tc = r
        .settings
        .time
        .map(|t| t.label())
        .unwrap_or_else(|| app.t(T::Unlimited).into());
    let color = match r.settings.color {
        ColorPref::White => app.t(T::White),
        ColorPref::Black => app.t(T::Black),
        ColorPref::Random => app.t(T::RandomColor),
    };
    format!(
        "{tc} · {}",
        fmt(app.t(T::PlaysAs), &[&color.to_lowercase()])
    )
}

/// Join-by-code input row.
pub fn join_by_code(app: &mut PocketApp, ui: &mut Ui) {
    let w = ui.available_width();
    let btn_w = 90.0;
    ui.horizontal(|ui| {
        let mut code = std::mem::take(&mut app.ui.join_code);
        let resp = widgets::text_input(
            ui,
            &mut code,
            app.t(T::InviteCode),
            (w - btn_w - SP_S).max(80.0),
        );
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if code.contains(':') {
            // A whole invite was pasted: keep just the code.
            code = crate::app::code_from_invite(&code).to_string();
        }
        app.ui.join_code = code;
        let ok = !app.ui.join_code.trim().is_empty();
        if (widgets::button_ex(ui, Kind::Primary, None, app.t(T::Join), Some(btn_w), ok).clicked()
            || enter)
            && ok
        {
            let c = app.ui.join_code.clone();
            app.join_code(&c);
        }
    });
}

/// My waiting room with code, copy and close.
pub fn own_room_card(app: &mut PocketApp, ui: &mut Ui, r: &RoomInfo) {
    let p = palette(ui.ctx());
    let ctx = ui.ctx().clone();
    let highlight = app.ui.created_room.as_deref() == Some(r.id.as_str());
    let frame_fill = if highlight { p.accent_soft } else { p.surface };
    egui::Frame::new()
        .fill(frame_fill)
        .stroke(egui::Stroke::new(
            1.0,
            if highlight {
                p.accent.gamma_multiply(0.5)
            } else {
                p.border
            },
        ))
        .corner_radius(egui::CornerRadius::same(crate::theme::R_CARD))
        .inner_margin(egui::Margin::same(SP_M as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let icon = if r.settings.visibility == Visibility::Public {
                    ph::GLOBE
                } else {
                    ph::LOCK
                };
                ui.label(
                    egui::RichText::new(icon)
                        .font(crate::theme::icon_font(18.0))
                        .color(p.muted),
                );
                ui.vertical(|ui| {
                    let title = match &r.invitee {
                        Some(i) => fmt(app.t(T::ReservedFor), &[&i.name]),
                        None => app.t(T::WaitingForOpponent).to_string(),
                    };
                    ui.label(egui::RichText::new(title).font(font_bold(FS_BODY)));
                    widgets::small(ui, &room_summary(app, r));
                });
            });
            if let Some(code) = &r.code {
                ui.add_space(SP_S);
                let w = ui.available_width();
                let (cr, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
                ui.painter()
                    .rect_filled(cr, egui::CornerRadius::same(6), p.surface_alt);
                ui.painter().text(
                    pos2(cr.left() + 12.0, cr.center().y),
                    Align2::LEFT_CENTER,
                    app.t(T::InviteCode),
                    font(FS_SMALL),
                    p.muted,
                );
                ui.painter().text(
                    pos2(cr.right() - 12.0, cr.center().y),
                    Align2::RIGHT_CENTER,
                    protocol::format_code(code),
                    egui::FontId::monospace(18.0),
                    p.text,
                );
            }
            ui.add_space(SP_S);
            ui.horizontal_wrapped(|ui| {
                if let Some(code) = r.code.clone()
                    && widgets::button_ex(
                        ui,
                        Kind::Primary,
                        Some(ph::COPY),
                        app.t(T::CopyInvite),
                        None,
                        true,
                    )
                    .clicked()
                {
                    let text = app.invite_text(&code);
                    app.copy(&ctx, text);
                }
                if widgets::button_ex(
                    ui,
                    Kind::Secondary,
                    Some(ph::X),
                    app.t(T::Close),
                    None,
                    true,
                )
                .clicked()
                {
                    app.cancel_room(&r.id);
                    if highlight {
                        app.ui.created_room = None;
                    }
                }
            });
        });
}

pub fn show(app: &mut PocketApp, ui: &mut Ui) {
    let p = palette(ui.ctx());
    ui.horizontal(|ui| {
        widgets::heading(ui, app.t(T::NavPlay));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::button_ex(
                ui,
                Kind::Primary,
                Some(ph::PLUS),
                app.t(T::CreateRoom),
                None,
                true,
            )
            .clicked()
            {
                app.ui.create.invite = None;
                app.go(Screen::CreateRoom);
            }
        });
    });
    ui.add_space(SP_S);
    join_by_code(app, ui);

    let own: Vec<RoomInfo> = app.store.own_rooms().into_iter().cloned().collect();
    if !own.is_empty() {
        ui.add_space(SP_L);
        widgets::section(ui, app.t(T::MyRooms));
        for r in &own {
            own_room_card(app, ui, r);
            ui.add_space(SP_S);
        }
    }

    ui.add_space(SP_L);
    widgets::section(ui, app.t(T::PublicRooms));
    let me = app.store.me_id().to_string();
    let rooms: Vec<RoomInfo> = app
        .store
        .lobby
        .iter()
        .filter(|r| r.creator.id != me)
        .cloned()
        .collect();
    widgets::card(ui, |ui| {
        if rooms.is_empty() {
            let t = if app.store.lobby_loaded || !app.is_connected() {
                app.t(T::NoPublicRooms)
            } else {
                app.t(T::Loading)
            };
            widgets::muted(ui, t);
            return;
        }
        ui.spacing_mut().item_spacing.y = 2.0;
        for r in &rooms {
            let w = ui.available_width();
            let (rect, resp) = ui.allocate_exact_size(vec2(w, 52.0), Sense::click());
            if resp.hovered() {
                ui.painter()
                    .rect_filled(rect, egui::CornerRadius::same(8), p.surface_alt);
            }
            let mut rui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect.shrink2(vec2(SP_S, 0.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            widgets::avatar(&mut rui, &r.creator.name, 32.0, None);
            let text_w = (rui.available_width() - 90.0).max(40.0);
            let (tr, _) = rui.allocate_exact_size(vec2(text_w, 44.0), Sense::hover());
            let name = widgets::elide(&rui, &r.creator.name, font_bold(FS_BODY), text_w);
            rui.painter().text(
                pos2(tr.left(), tr.top() + 13.0),
                Align2::LEFT_CENTER,
                name,
                font_bold(FS_BODY),
                p.text,
            );
            let sum = widgets::elide(&rui, &room_summary(app, r), font(FS_SMALL), text_w);
            rui.painter().text(
                pos2(tr.left(), tr.top() + 31.0),
                Align2::LEFT_CENTER,
                sum,
                font(FS_SMALL),
                p.muted,
            );
            rui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::button_ex(ui, Kind::Primary, None, app.t(T::Join), Some(80.0), true)
                    .clicked()
                {
                    app.join_room(&r.id);
                }
            });
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .double_clicked()
            {
                app.join_room(&r.id);
            }
        }
    });
}

pub fn create(app: &mut PocketApp, ui: &mut Ui) {
    let title = match &app.ui.create.invite {
        Some(f) => format!("{} · {}", app.t(T::Invite), f.name),
        None => app.t(T::NewRoomTitle).to_string(),
    };
    widgets::heading(ui, &title);
    ui.add_space(SP_M);
    let w = ui.available_width();
    widgets::card(ui, |ui| {
        let cw = ui.available_width();
        if app.ui.create.invite.is_none() {
            widgets::section(ui, app.t(T::Visibility));
            let mut v = app.ui.create.visibility;
            widgets::segmented(
                ui,
                &mut v,
                &[
                    (Visibility::Private, app.t(T::Private)),
                    (Visibility::Public, app.t(T::Public)),
                ],
                cw,
            );
            app.ui.create.visibility = v;
            widgets::small(
                ui,
                if v == Visibility::Public {
                    app.t(T::PublicDesc)
                } else {
                    app.t(T::PrivateDesc)
                },
            );
            ui.add_space(SP_M);
        }
        widgets::section(ui, app.t(T::YourColor));
        let mut c = app.ui.create.color;
        widgets::segmented(
            ui,
            &mut c,
            &[
                (ColorPref::White, app.t(T::White)),
                (ColorPref::Random, app.t(T::RandomColor)),
                (ColorPref::Black, app.t(T::Black)),
            ],
            cw,
        );
        app.ui.create.color = c;
        ui.add_space(SP_M);
        widgets::section(ui, app.t(T::TimeControl));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let cur = app.ui.create.tc;
            if chip(
                ui,
                &format!("∞ {}", app.t(T::Unlimited)),
                cur == TcChoice::None,
            ) {
                app.ui.create.tc = TcChoice::None;
            }
            for (m, i) in TC_PRESETS {
                if chip(ui, &format!("{m}+{i}"), cur == TcChoice::Preset(m, i)) {
                    app.ui.create.tc = TcChoice::Preset(m, i);
                }
            }
            if chip(ui, app.t(T::Custom), cur == TcChoice::Custom) {
                app.ui.create.tc = TcChoice::Custom;
            }
        });
        match app.ui.create.tc {
            TcChoice::None => {
                ui.add_space(4.0);
                widgets::small(ui, app.t(T::CorrespondenceHint));
            }
            TcChoice::Custom => {
                ui.add_space(SP_S);
                ui.horizontal_wrapped(|ui| {
                    ui.label(app.t(T::Minutes));
                    ui.add(
                        egui::DragValue::new(&mut app.ui.create.custom_min)
                            .range(0.5..=180.0)
                            .speed(0.5)
                            .fixed_decimals(1),
                    );
                    ui.add_space(SP_M);
                    ui.label(app.t(T::IncrementSec));
                    ui.add(
                        egui::DragValue::new(&mut app.ui.create.custom_inc)
                            .range(0.0..=180.0)
                            .speed(1.0)
                            .fixed_decimals(0),
                    );
                });
            }
            _ => {}
        }
    });
    ui.add_space(SP_M);
    let _ = w;
    ui.horizontal(|ui| {
        let label = if app.ui.create.invite.is_some() {
            app.t(T::Invite)
        } else {
            app.t(T::CreateAndWait)
        };
        if widgets::button_ex(
            ui,
            Kind::Primary,
            Some(ph::CHECK),
            label,
            None,
            app.is_connected(),
        )
        .clicked()
        {
            app.create_room();
        }
        if widgets::secondary(ui, app.t(T::Cancel)).clicked() {
            app.ui.create.invite = None;
            app.back();
        }
    });
    let _ = CONTROL_H;
}
