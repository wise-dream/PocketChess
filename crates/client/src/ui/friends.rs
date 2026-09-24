//! Friends: own code, add by code, requests, friend list with presence, recent opponents.

use super::widgets::{self, Kind};
use crate::app::{PocketApp, Screen};
use crate::i18n::T;
use crate::theme::{FS_BODY, FS_SMALL, SP_L, SP_M, SP_S, font, font_bold, palette};
use egui::{Align2, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as ph;
use protocol::{Command, FriendInfo, FriendState, UserInfo};

pub fn show(app: &mut PocketApp, ui: &mut Ui) {
    let p = palette(ui.ctx());
    let ctx = ui.ctx().clone();
    widgets::heading(ui, app.t(T::FriendsTitle));
    ui.add_space(SP_M);

    widgets::card(ui, |ui| {
        widgets::section(ui, app.t(T::YourFriendCode));
        let code = app
            .store
            .me
            .as_ref()
            .map(|m| protocol::format_code(&m.friend_code))
            .unwrap_or_else(|| "—".into());
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&code).font(egui::FontId::monospace(18.0)));
            if app.store.me.is_some()
                && widgets::icon_button(ui, ph::COPY, app.t(T::Copied)).clicked()
            {
                app.copy(&ctx, code.clone());
            }
        });
        ui.add_space(SP_S);
        widgets::section(ui, app.t(T::AddFriend));
        let w = ui.available_width();
        ui.horizontal(|ui| {
            let mut c = std::mem::take(&mut app.ui.friend_code);
            let resp = widgets::text_input(ui, &mut c, app.t(T::FriendCode), (w - 98.0).max(80.0));
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            app.ui.friend_code = c;
            let ok = !app.ui.friend_code.trim().is_empty();
            if (widgets::button_ex(ui, Kind::Primary, None, app.t(T::Add), Some(90.0), ok)
                .clicked()
                || enter)
                && ok
            {
                let c = app.ui.friend_code.clone();
                app.add_friend(&c);
            }
        });
    });

    let all = app.store.friends.friends.clone();
    let incoming: Vec<&FriendInfo> = all
        .iter()
        .filter(|f| f.state == FriendState::Incoming)
        .collect();
    let friends: Vec<&FriendInfo> = all
        .iter()
        .filter(|f| f.state != FriendState::Incoming)
        .collect();

    if !incoming.is_empty() {
        ui.add_space(SP_L);
        widgets::section(ui, app.t(T::Pending));
        widgets::card(ui, |ui| {
            for f in incoming {
                ui.horizontal(|ui| {
                    widgets::avatar(ui, &f.user.name, 32.0, None);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(&f.user.name).strong());
                        widgets::small(ui, app.t(T::WantsToBeFriends));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::icon_button(ui, ph::X, app.t(T::Decline)).clicked() {
                            app.friend_cmd(Command::RemoveFriend {
                                user_id: f.user.id.clone(),
                            });
                        }
                        if widgets::icon_button_sized(ui, ph::CHECK, app.t(T::Accept), 32.0, true)
                            .clicked()
                        {
                            app.friend_cmd(Command::AcceptFriend {
                                user_id: f.user.id.clone(),
                            });
                        }
                    });
                });
            }
        });
    }

    ui.add_space(SP_L);
    widgets::section(ui, app.t(T::FriendsTitle));
    widgets::card(ui, |ui| {
        if friends.is_empty() {
            widgets::muted(ui, app.t(T::NoFriends));
            return;
        }
        ui.spacing_mut().item_spacing.y = 2.0;
        let mut sorted = friends.clone();
        sorted.sort_by_key(|f| {
            (
                f.state != FriendState::Friend,
                !f.online,
                f.user.name.to_lowercase(),
            )
        });
        for f in sorted {
            friend_row(app, ui, f, p);
        }
    });

    let recent: Vec<UserInfo> = app
        .store
        .friends
        .recent
        .iter()
        .filter(|u| !all.iter().any(|f| f.user.id == u.id))
        .cloned()
        .collect();
    if !recent.is_empty() {
        ui.add_space(SP_L);
        widgets::section(ui, app.t(T::RecentOpponents));
        widgets::card(ui, |ui| {
            for u in recent {
                ui.horizontal(|ui| {
                    widgets::avatar(ui, &u.name, 28.0, None);
                    let w = (ui.available_width() - 40.0).max(20.0);
                    let name = widgets::elide(ui, &u.name, font(FS_BODY), w);
                    ui.label(name);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::icon_button(ui, ph::USER_PLUS, app.t(T::AddFriend)).clicked() {
                            app.add_friend_user(&u.id);
                        }
                    });
                });
            }
        });
    }
}

fn friend_row(app: &mut PocketApp, ui: &mut Ui, f: &FriendInfo, p: &crate::theme::Palette) {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 48.0), Sense::hover());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(8), p.surface_alt);
    }
    let mut rui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(SP_S, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let friend = f.state == FriendState::Friend;
    widgets::avatar(&mut rui, &f.user.name, 32.0, friend.then_some(f.online));
    let buttons_w = if friend { 2.0 * 32.0 + 100.0 } else { 40.0 };
    let tw = (rui.available_width() - buttons_w).max(30.0);
    let (tr, _) = rui.allocate_exact_size(vec2(tw, 40.0), Sense::hover());
    let name = widgets::elide(&rui, &f.user.name, font_bold(FS_BODY), tw);
    rui.painter().text(
        pos2(tr.left(), tr.top() + 12.0),
        Align2::LEFT_CENTER,
        name,
        font_bold(FS_BODY),
        p.text,
    );
    let sub = match f.state {
        FriendState::Friend => {
            if f.online {
                app.t(T::Online)
            } else {
                app.t(T::Offline)
            }
        }
        _ => app.t(T::RequestSent),
    };
    rui.painter().text(
        pos2(tr.left(), tr.top() + 29.0),
        Align2::LEFT_CENTER,
        sub,
        font(FS_SMALL),
        p.muted,
    );
    rui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if widgets::icon_button(ui, ph::TRASH, app.t(T::Remove)).clicked() {
            app.friend_cmd(Command::RemoveFriend {
                user_id: f.user.id.clone(),
            });
        }
        if friend
            && widgets::button_ex(
                ui,
                Kind::Secondary,
                Some(ph::PAPER_PLANE_TILT),
                app.t(T::Invite),
                None,
                app.is_connected(),
            )
            .clicked()
        {
            app.ui.create.invite = Some(f.user.clone());
            app.go(Screen::CreateRoom);
        }
    });
}
