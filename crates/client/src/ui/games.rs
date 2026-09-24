//! Active games and finished games (history).

use super::widgets::{self, Kind};
use crate::app::{PocketApp, SummaryExt};
use crate::i18n::{T, fmt};
use crate::theme::{FS_BODY, FS_SMALL, SP_M, SP_S, board_colors, font, font_bold, palette};
use chess_core::Color;
use egui::{Align2, Rect, Sense, Ui, pos2, vec2};
use egui_phosphor::regular as ph;
use protocol::GameSummary;

/// One game in a list. Returns true if clicked.
pub fn game_row(app: &mut PocketApp, ui: &mut Ui, g: &GameSummary) -> bool {
    let p = palette(ui.ctx());
    let me = app.store.me_id().to_string();
    let my_color = g.color_of_summary(&me).unwrap_or(Color::White);
    let opp = g.opponent_of(&me).clone();
    let my_turn = g.result.is_none() && g.side_to_move() == my_color;
    let h = 60.0;
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(8), p.surface_alt);
    }
    let thumb = Rect::from_min_size(rect.min + vec2(6.0, 6.0), vec2(48.0, 48.0));
    crate::board::thumbnail(
        ui,
        thumb,
        &mut app.thumbs,
        &g.fen,
        board_colors(app.settings.board_theme),
        my_color,
    );
    let x = thumb.right() + SP_M;
    // Right side: badge
    let mut right = rect.right() - SP_S;
    let badge: Option<(String, egui::Color32, egui::Color32)> = if let Some(r) = g.result_for(&me) {
        Some(match r {
            1 => (app.t(T::Win).into(), p.on_accent, p.success),
            0 => (app.t(T::ResultDraw).into(), p.text, p.surface_alt),
            _ => (app.t(T::Loss).into(), egui::Color32::WHITE, p.danger),
        })
    } else if my_turn {
        Some((app.t(T::YourMove).into(), p.on_accent, p.accent))
    } else {
        None
    };
    if let Some((text, fg, bg)) = badge
        && w > 260.0
    {
        let f = font_bold(FS_SMALL - 1.0);
        let gl = ui.painter().layout_no_wrap(text.clone(), f.clone(), fg);
        let br = Rect::from_min_size(
            pos2(right - gl.size().x - 14.0, rect.center().y - 10.0),
            vec2(gl.size().x + 14.0, 20.0),
        );
        ui.painter()
            .rect_filled(br, egui::CornerRadius::same(10), bg);
        ui.painter()
            .text(br.center(), Align2::CENTER_CENTER, text, f, fg);
        right = br.left() - SP_S;
    } else if my_turn {
        ui.painter()
            .circle_filled(pos2(right - 5.0, rect.center().y), 5.0, p.accent);
        right -= 16.0;
    }
    let avail = (right - x).max(20.0);
    // Line 1: opponent + presence
    let name_f = if my_turn {
        font_bold(FS_BODY)
    } else {
        font(FS_BODY)
    };
    let name = widgets::elide(ui, &opp.name, name_f.clone(), avail - 14.0);
    let nr = ui.painter().text(
        pos2(x, rect.top() + 20.0),
        Align2::LEFT_CENTER,
        name,
        name_f,
        p.text,
    );
    if g.result.is_none() {
        ui.painter().circle_filled(
            pos2(nr.right() + 8.0, nr.center().y),
            3.5,
            if opp.online { p.success } else { p.faint },
        );
    }
    // Line 2: details
    let tc = g.time.map(|t| t.label()).unwrap_or_else(|| "∞".into());
    let colour = if my_color == Color::White {
        app.t(T::White)
    } else {
        app.t(T::Black)
    };
    let detail = match (g.result, g.reason, g.ended_at) {
        (Some(_), Some(reason), Some(ended)) => format!(
            "{} · {} · {}",
            app.reason_text(reason),
            tc,
            widgets::format_date(ended)
        ),
        _ => format!(
            "{colour} · {tc} · {}",
            fmt(app.t(T::MoveN), &[&(g.ply / 2 + 1).to_string()])
        ),
    };
    let detail = widgets::elide(ui, &detail, font(FS_SMALL), avail);
    ui.painter().text(
        pos2(x, rect.top() + 40.0),
        Align2::LEFT_CENTER,
        detail,
        font(FS_SMALL),
        p.muted,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

pub fn active(app: &mut PocketApp, ui: &mut Ui) {
    widgets::heading(ui, app.t(T::ActiveGames));
    ui.add_space(SP_S);
    let me = app.store.me_id().to_string();
    let mut games = app.store.active.clone();
    // My move first, then most recently updated.
    games.sort_by_key(|g| {
        (
            g.color_of_summary(&me) != Some(g.side_to_move()),
            std::cmp::Reverse(g.updated_at),
        )
    });
    if games.is_empty() {
        widgets::card(ui, |ui| {
            widgets::muted(ui, app.t(T::NoActiveGames));
            ui.add_space(SP_S);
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
                app.go(crate::app::Screen::CreateRoom);
            }
        });
        return;
    }
    widgets::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for g in &games {
            if game_row(app, ui, g) {
                app.open_game(&g.id);
            }
        }
    });
}

pub fn history(app: &mut PocketApp, ui: &mut Ui) {
    widgets::heading(ui, app.t(T::HistoryTitle));
    ui.add_space(SP_S);
    let games = app.store.history.clone();
    if games.is_empty() {
        widgets::card(ui, |ui| {
            if app.store.history_loaded || !app.is_connected() {
                widgets::muted(ui, app.t(T::NoHistory));
            } else {
                widgets::muted(ui, app.t(T::Loading));
            }
        });
        return;
    }
    widgets::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for g in &games {
            if game_row(app, ui, g) {
                app.open_game(&g.id);
            }
        }
    });
    if app.store.history_more {
        ui.add_space(SP_S);
        if widgets::secondary(ui, app.t(T::LoadMore)).clicked() {
            app.load_history(true);
        }
    }
}
