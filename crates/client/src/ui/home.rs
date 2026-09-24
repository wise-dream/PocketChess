//! Home: quick actions, games waiting for me, invitations, my rooms.

use super::widgets::{self, Kind};
use crate::app::{PocketApp, Screen, SummaryExt};
use crate::i18n::{T, fmt};
use crate::net::ConnState;
use crate::theme::{SP_L, SP_M, SP_S, palette};
use egui::Ui;
use egui_phosphor::regular as ph;
use protocol::RoomInfo;

pub fn connection_banner(app: &mut PocketApp, ui: &mut Ui) {
    if app.is_connected() {
        return;
    }
    let p = palette(ui.ctx());
    let text = super::conn_text(app);
    let detail = match &app.conn {
        ConnState::Waiting { error, .. } => Some(error.clone()),
        _ => None,
    };
    egui::Frame::new()
        .fill(p.warning.gamma_multiply(0.15))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(ph::WIFI_SLASH)
                        .font(crate::theme::icon_font(16.0))
                        .color(p.warning),
                );
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(text).strong());
                    if let Some(d) = detail {
                        widgets::small(
                            ui,
                            &format!(
                                "{} · {d}",
                                crate::app::display_server(&app.settings.server_url)
                            ),
                        );
                    }
                });
                if matches!(app.conn, ConnState::Waiting { .. }) {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::secondary(ui, app.t(T::RetryNow)).clicked() {
                            app.retry_now();
                        }
                    });
                }
            });
        });
    ui.add_space(SP_M);
}

pub fn show(app: &mut PocketApp, ui: &mut Ui) {
    connection_banner(app, ui);
    let name = app
        .store
        .me
        .as_ref()
        .map(|m| m.name.clone())
        .unwrap_or_else(|| app.settings.name.clone());
    widgets::heading(ui, &fmt(app.t(T::Hello), &[&name]));
    ui.add_space(SP_M);

    // Quick actions
    widgets::card(ui, |ui| {
        widgets::section(ui, app.t(T::QuickPlay));
        let w = ui.available_width();
        if w >= 420.0 {
            ui.horizontal(|ui| {
                if widgets::button_ex(
                    ui,
                    Kind::Primary,
                    Some(ph::PLUS),
                    app.t(T::CreateRoom),
                    Some(170.0),
                    true,
                )
                .clicked()
                {
                    app.ui.create.invite = None;
                    app.go(Screen::CreateRoom);
                }
                ui.add_space(SP_S);
                ui.vertical(|ui| super::rooms::join_by_code(app, ui));
            });
        } else {
            if widgets::button_ex(
                ui,
                Kind::Primary,
                Some(ph::PLUS),
                app.t(T::CreateRoom),
                Some(w),
                true,
            )
            .clicked()
            {
                app.ui.create.invite = None;
                app.go(Screen::CreateRoom);
            }
            ui.add_space(4.0);
            super::rooms::join_by_code(app, ui);
        }
    });

    // Invitations from friends
    let invites: Vec<RoomInfo> = app.store.invites().into_iter().cloned().collect();
    if !invites.is_empty() {
        ui.add_space(SP_L);
        widgets::section(ui, app.t(T::Invitations));
        for r in &invites {
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    widgets::avatar(ui, &r.creator.name, 32.0, None);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(fmt(app.t(T::InvitesYou), &[&r.creator.name]))
                                .strong(),
                        );
                        widgets::small(ui, &super::rooms::room_summary(app, r));
                    });
                });
                ui.add_space(SP_S);
                ui.horizontal(|ui| {
                    if widgets::button_ex(
                        ui,
                        Kind::Primary,
                        Some(ph::CHECK),
                        app.t(T::Accept),
                        None,
                        true,
                    )
                    .clicked()
                    {
                        app.join_room(&r.id);
                    }
                    if widgets::secondary(ui, app.t(T::Decline)).clicked() {
                        app.decline_invite(&r.id);
                    }
                });
            });
            ui.add_space(SP_S);
        }
    }

    // Games
    let me = app.store.me_id().to_string();
    let games = app.store.active.clone();
    let (mine, theirs): (Vec<_>, Vec<_>) = games
        .into_iter()
        .partition(|g| g.color_of_summary(&me) == Some(g.side_to_move()));
    if !mine.is_empty() {
        ui.add_space(SP_L);
        widgets::section(ui, app.t(T::YourTurnGames));
        widgets::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for g in &mine {
                if super::games::game_row(app, ui, g) {
                    app.open_game(&g.id);
                }
            }
        });
    }
    if !theirs.is_empty() {
        ui.add_space(SP_L);
        widgets::section(ui, app.t(T::WaitingGames));
        widgets::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for g in &theirs {
                if super::games::game_row(app, ui, g) {
                    app.open_game(&g.id);
                }
            }
        });
    }

    // Own waiting rooms
    let own: Vec<RoomInfo> = app.store.own_rooms().into_iter().cloned().collect();
    if !own.is_empty() {
        ui.add_space(SP_L);
        widgets::section(ui, app.t(T::MyRooms));
        for r in &own {
            super::rooms::own_room_card(app, ui, r);
            ui.add_space(SP_S);
        }
    }

    if mine.is_empty() && theirs.is_empty() && own.is_empty() && app.store.active_loaded {
        ui.add_space(SP_L);
        widgets::muted(ui, app.t(T::NoActiveGames));
    }
}
