//! Game screen in three layouts: full (side panel), compact and mini.

use super::Chrome;
use super::widgets::{self, Kind, format_clock};
use crate::app::PocketApp;
use crate::board::{self, BoardInput};
use crate::i18n::{T, fmt};
use crate::settings::ViewMode;
use crate::theme::{
    CONTROL_H, FS_BODY, FS_SMALL, R_CARD, R_CONTROL, SP_L, SP_M, SP_S, board_colors, font,
    font_bold, palette,
};
use chess_core::Color;
use egui::{Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};
use egui_phosphor::regular as ph;
use protocol::{Command, GameStatus};

pub fn show(app: &mut PocketApp, ui: &mut Ui, id: &str, chrome: Chrome) {
    let rect = ui.max_rect();
    if !app.store.games.contains_key(id) {
        let p = palette(ui.ctx());
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            app.t(T::Loading),
            font(FS_BODY),
            p.muted,
        );
        return;
    }
    match chrome {
        Chrome::None => mini(app, ui, id, rect),
        Chrome::TopBar if crate::MOBILE && phone(app, ui, id, rect) => {}
        Chrome::TopBar | Chrome::GameCompact => {
            compact(app, ui, id, rect, chrome == Chrome::GameCompact)
        }
        Chrome::Sidebar { .. } => full(app, ui, id, rect),
    }
}

fn orientation(app: &PocketApp, id: &str) -> Color {
    let me = app.store.me_id();
    let base = app
        .store
        .games
        .get(id)
        .and_then(|g| g.my_color(me))
        .unwrap_or(Color::White);
    if app.settings.is_flipped(id) {
        base.opposite()
    } else {
        base
    }
}

fn draw_board(app: &mut PocketApp, ui: &mut Ui, id: &str, rect: Rect) {
    let me = app.store.me_id().to_string();
    let o = orientation(app, id);
    let Some(gv) = app.store.games.get(id) else {
        return;
    };
    let movable = if gv.my_turn(&me) {
        gv.my_color(&me)
    } else {
        None
    };
    let premove_color = if app.settings.premoves && gv.is_active() && movable.is_none() {
        gv.my_color(&me)
    } else {
        None
    };
    let no_premoves = Vec::new();
    let inp = BoardInput {
        id: board::board_id(id),
        game: &gv.display,
        ply: gv.shown_ply(),
        orientation: o,
        movable,
        colors: board_colors(app.settings.board_theme),
        show_coords: app.settings.show_coords,
        show_legal: app.settings.show_legal,
        show_last_move: app.settings.show_last_move,
        anim: if app.settings.animations {
            gv.anim
        } else {
            None
        },
        premove_color,
        premoves: app.ui.premoves.get(id).unwrap_or(&no_premoves),
        draw_mode: app.ui.draw_mode,
    };
    let out = board::show(ui, rect, &mut app.pieces, inp);
    if let Some(mv) = out.mv {
        let now = ui.input(|i| i.time);
        app.play_move(id, mv, out.dragged, now);
    }
    if out.cancel_premoves {
        app.ui.premoves.remove(id);
    }
    if let Some(mv) = out.premove {
        app.ui.premoves.entry(id.to_string()).or_default().push(mv);
    }
}

/// Player strip: avatar, name, presence, turn marker, clock.
fn player_strip(app: &PocketApp, ui: &mut Ui, rect: Rect, id: &str, color: Color, size: f32) {
    let p = palette(ui.ctx());
    let me = app.store.me_id();
    let Some(gv) = app.store.games.get(id) else {
        return;
    };
    let pl = gv.state.player(color);
    let is_me = pl.id == me;
    let to_move = gv.is_active() && gv.display.side_to_move() == color;
    let mut x = rect.left();
    let cy = rect.center().y;
    let av = size;
    let av_rect = Rect::from_center_size(pos2(x + av / 2.0, cy), vec2(av, av));
    ui.painter()
        .circle_filled(av_rect.center(), av / 2.0, widgets::avatar_color(&pl.name));
    ui.painter().text(
        av_rect.center(),
        Align2::CENTER_CENTER,
        pl.name
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default(),
        font_bold(av * 0.48),
        Color32::WHITE,
    );
    if !is_me {
        let dc = av_rect.center() + vec2(av * 0.36, av * 0.36);
        let r = (av * 0.15).max(3.0);
        ui.painter().circle_filled(dc, r + 1.5, p.bg);
        ui.painter()
            .circle_filled(dc, r, if pl.online { p.success } else { p.faint });
    }
    x += av + SP_S;
    // Clock box on the right.
    let mut right = rect.right();
    if let Some(ms) = gv.remaining_ms(color) {
        let running = gv.state.clock.and_then(|c| c.running) == Some(color);
        let text = format_clock(ms);
        let f = font_bold(if size >= 30.0 { 17.0 } else { 14.0 });
        let g = ui.painter().layout_no_wrap(text.clone(), f.clone(), p.text);
        // Width from a template of the same length, so the box does not twitch as digits change.
        let template: String = text
            .chars()
            .map(|c| if c.is_ascii_digit() { '0' } else { c })
            .collect();
        let tw = ui
            .painter()
            .layout_no_wrap(template, f.clone(), p.text)
            .size()
            .x;
        let w = g.size().x.max(tw) + 18.0;
        let h = (size + 4.0).min(rect.height());
        let r = Rect::from_min_max(pos2(right - w, cy - h / 2.0), pos2(right, cy + h / 2.0));
        let (bg, fg) = if running && ms < 20_000 {
            (p.danger, Color32::WHITE)
        } else if running {
            (p.accent, p.on_accent)
        } else {
            (p.surface_alt, p.muted)
        };
        ui.painter()
            .rect_filled(r, CornerRadius::same(R_CONTROL), bg);
        ui.painter()
            .text(r.center(), Align2::CENTER_CENTER, text, f, fg);
        right = r.left() - SP_S;
    }
    // Turn marker
    if to_move {
        let c = pos2(right - 5.0, cy);
        ui.painter().circle_filled(c, 4.5, p.accent);
        right -= 16.0;
    }
    let label = if is_me && size >= 30.0 {
        format!("{} ({})", pl.name, app.t(T::You))
    } else {
        pl.name.clone()
    };
    let f = if to_move {
        font_bold(FS_BODY)
    } else {
        font(FS_BODY)
    };
    let text = widgets::elide(ui, &label, f.clone(), (right - x).max(10.0));
    ui.painter()
        .text(pos2(x, cy), Align2::LEFT_CENTER, text, f, p.text);
}

fn status_text(app: &PocketApp, p: &crate::theme::Palette, id: &str) -> (String, Color32, bool) {
    let me = app.store.me_id();
    let Some(gv) = app.store.games.get(id) else {
        return (String::new(), p.muted, false);
    };
    if gv.state.status == GameStatus::Finished {
        return (app.result_text(gv), p.text, true);
    }
    if gv.my_turn(me) {
        let check = gv.display.in_check();
        let t = if check {
            format!("{} · {}", app.t(T::YourMove), app.t(T::Check))
        } else {
            app.t(T::YourMove).to_string()
        };
        (t, p.accent, true)
    } else if gv.my_color(me).is_some() {
        (
            fmt(app.t(T::TheirMove), &[&gv.opponent(me).name]),
            p.muted,
            false,
        )
    } else {
        let t = if gv.display.side_to_move() == Color::White {
            T::WhiteToMove
        } else {
            T::BlackToMove
        };
        (app.t(t).into(), p.muted, false)
    }
}

// ---------------------------------------------------------------------- full

fn full(app: &mut PocketApp, ui: &mut Ui, id: &str, rect: Rect) {
    let area = rect.shrink(SP_L);
    let panel_w = (area.width() * 0.34).clamp(250.0, 340.0);
    let ppp = ui.ctx().pixels_per_point();
    let side_by_side = area.width() - panel_w - SP_L >= 280.0;
    if side_by_side {
        let board_avail =
            Rect::from_min_size(area.min, vec2(area.width() - panel_w - SP_L, area.height()));
        let b = board::fit_board(board_avail, ppp);
        // Board + panel form one centred block; the panel matches the board height
        // (but never gets shorter than what its controls need).
        let block_w = b.width() + SP_L + panel_w;
        let dx = ((area.width() - block_w) / 2.0).max(0.0) + area.left() - b.left();
        let b = b.translate(vec2(dx, 0.0));
        let panel_h = b.height().max(420.0).min(area.height());
        let top = (b.center().y - panel_h / 2.0).max(area.top());
        let panel = Rect::from_min_size(pos2(b.right() + SP_L, top), vec2(panel_w, panel_h));
        draw_board(app, ui, id, b);
        side_panel(app, ui, id, panel);
    } else {
        stacked(app, ui, id, area);
    }
}

fn side_panel(app: &mut PocketApp, ui: &mut Ui, id: &str, rect: Rect) {
    let p = palette(ui.ctx());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(R_CARD), p.surface);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(R_CARD),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(SP_M);
    let o = orientation(app, id);
    let strip_h = 40.0;
    let top = Rect::from_min_size(inner.min, vec2(inner.width(), strip_h));
    let bottom = Rect::from_min_max(pos2(inner.left(), inner.bottom() - strip_h), inner.max);
    player_strip(app, ui, top, id, o.opposite(), 32.0);
    player_strip(app, ui, bottom, id, o, 32.0);
    ui.painter().hline(
        inner.x_range(),
        top.bottom() + SP_S,
        Stroke::new(1.0, p.border),
    );
    ui.painter().hline(
        inner.x_range(),
        bottom.top() - SP_S,
        Stroke::new(1.0, p.border),
    );
    let mid = Rect::from_min_max(
        pos2(inner.left(), top.bottom() + SP_M + 2.0),
        pos2(inner.right(), bottom.top() - SP_M - 2.0),
    );
    panel_body(app, ui, id, mid);
}

/// Status, offers, move list and game controls (the move list takes the spare height).
fn panel_body(app: &mut PocketApp, ui: &mut Ui, id: &str, mid: Rect) {
    let mut mui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(mid)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    mui.set_clip_rect(mid);
    // Status
    let (text, color, strong) = status_text(app, palette(ui.ctx()), id);
    mui.label(
        egui::RichText::new(text)
            .font(if strong {
                font_bold(FS_BODY)
            } else {
                font(FS_BODY)
            })
            .color(color),
    );
    offers(app, &mut mui, id);
    // Controls are stacked from the bottom; the move list fills what remains.
    let bottom_h = CONTROL_H * 3.0 + SP_S * 2.0;
    let controls = Rect::from_min_max(pos2(mid.left(), mid.bottom() - bottom_h), mid.max);
    let mut cui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(controls)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    nav_row(app, &mut cui, id);
    action_buttons(app, &mut cui, id);
    let list_h = (controls.top() - SP_S - mui.cursor().top()).max(0.0);
    if list_h > 40.0 {
        moves_list(app, &mut mui, id, list_h);
    }
}

fn stacked(app: &mut PocketApp, ui: &mut Ui, id: &str, area: Rect) {
    let o = orientation(app, id);
    let strip = 36.0;
    let controls = CONTROL_H + SP_S;
    let offer_h = if has_incoming_offer(app, id) {
        CONTROL_H + SP_S
    } else {
        0.0
    };
    let ppp = ui.ctx().pixels_per_point();
    let board_avail = Rect::from_min_max(
        pos2(area.left(), area.top() + strip + SP_S),
        pos2(
            area.right(),
            area.bottom() - strip - SP_S - controls - offer_h,
        ),
    );
    let b = board::fit_board(board_avail, ppp);
    let b = b.translate(vec2(0.0, board_avail.top() - b.top()));
    let top = Rect::from_min_size(
        pos2(b.left(), b.top() - strip - SP_S / 2.0),
        vec2(b.width(), strip),
    );
    let bottom = Rect::from_min_size(
        pos2(b.left(), b.bottom() + SP_S / 2.0),
        vec2(b.width(), strip),
    );
    player_strip(app, ui, top, id, o.opposite(), 28.0);
    draw_board(app, ui, id, b);
    player_strip(app, ui, bottom, id, o, 28.0);
    let ctrl = Rect::from_min_size(
        pos2(b.left(), bottom.bottom() + SP_S / 2.0),
        vec2(b.width(), CONTROL_H + offer_h),
    );
    let mut cui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(ctrl)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    if offer_h > 0.0 {
        offers(app, &mut cui, id);
    }
    control_row(app, &mut cui, id, false);
}

// ---------------------------------------------------------------------- compact

fn compact(app: &mut PocketApp, ui: &mut Ui, id: &str, rect: Rect, own_nav: bool) {
    let pad = if rect.width() < 360.0 { 6.0 } else { SP_S };
    let area = rect.shrink(pad);
    let o = orientation(app, id);
    let strip = 30.0;
    let offer_h = if has_incoming_offer(app, id) {
        CONTROL_H + 4.0
    } else {
        0.0
    };
    let controls = CONTROL_H;
    let ppp = ui.ctx().pixels_per_point();
    let board_avail = Rect::from_min_max(
        pos2(area.left(), area.top() + strip + 4.0),
        pos2(
            area.right(),
            area.bottom() - strip - 4.0 - controls - offer_h - 4.0,
        ),
    );
    let b = board::fit_board(board_avail, ppp);
    let b = b.translate(vec2(0.0, board_avail.top() - b.top()));
    let top = Rect::from_min_size(
        pos2(b.left(), b.top() - strip - 2.0),
        vec2(b.width(), strip),
    );
    let bottom = Rect::from_min_size(pos2(b.left(), b.bottom() + 2.0), vec2(b.width(), strip));
    player_strip(app, ui, top, id, o.opposite(), 22.0);
    draw_board(app, ui, id, b);
    player_strip(app, ui, bottom, id, o, 22.0);
    let ctrl = Rect::from_min_size(
        pos2(b.left(), bottom.bottom() + 4.0),
        vec2(b.width(), controls + offer_h),
    );
    let mut cui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(ctrl)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    if offer_h > 0.0 {
        offers(app, &mut cui, id);
    }
    control_row(app, &mut cui, id, own_nav);
}

/// One row: [back] ◀ ▶  status …  ⋯
/// Portrait phone: board on top, then a card with the move list and all game controls
/// (a phone screen is tall enough that nothing needs to hide behind the "more" menu).
/// Returns false, drawing nothing, when the screen is too short for it.
fn phone(app: &mut PocketApp, ui: &mut Ui, id: &str, rect: Rect) -> bool {
    let area = rect.shrink(SP_S);
    let strip = 34.0;
    let panel_min = CONTROL_H * 3.0 + SP_S * 2.0 + 2.0 * SP_M + 28.0;
    let ppp = ui.ctx().pixels_per_point();
    let board_avail = Rect::from_min_max(
        pos2(area.left(), area.top() + strip + 4.0),
        pos2(area.right(), area.bottom() - strip - 4.0 - SP_S - panel_min),
    );
    if board_avail.height() < 240.0 || board_avail.height() < board_avail.width() * 0.8 {
        return false;
    }
    let b = board::fit_board(board_avail, ppp);
    let b = b.translate(vec2(0.0, board_avail.top() - b.top()));
    let o = orientation(app, id);
    let top = Rect::from_min_size(
        pos2(b.left(), b.top() - strip - 2.0),
        vec2(b.width(), strip),
    );
    let bottom = Rect::from_min_size(pos2(b.left(), b.bottom() + 2.0), vec2(b.width(), strip));
    player_strip(app, ui, top, id, o.opposite(), 26.0);
    draw_board(app, ui, id, b);
    player_strip(app, ui, bottom, id, o, 26.0);

    let card = Rect::from_min_max(
        pos2(area.left(), bottom.bottom() + SP_S),
        pos2(area.right(), area.bottom()),
    );
    let p = palette(ui.ctx());
    ui.painter()
        .rect_filled(card, CornerRadius::same(R_CARD), p.surface);
    ui.painter().rect_stroke(
        card,
        CornerRadius::same(R_CARD),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );
    panel_body(app, ui, id, card.shrink(SP_M));
    true
}

fn control_row(app: &mut PocketApp, ui: &mut Ui, id: &str, own_nav: bool) {
    let ctx = ui.ctx().clone();
    let p = palette(&ctx);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if own_nav {
            let resp = widgets::icon_button_sized(ui, ph::LIST, app.t(T::MoreActions), 30.0, false);
            // Connection state as a dot on the menu button.
            ui.painter().circle_filled(
                resp.rect.right_top() + vec2(-6.0, 6.0),
                3.5,
                super::conn_color(app, p),
            );
            egui::Popup::menu(&resp).width(220.0).show(|ui| {
                super::main_menu(app, ui, &ctx);
            });
        }
        nav_buttons(app, ui, id, 30.0, false);
        if crate::MOBILE {
            draw_toggle(app, ui, 30.0);
        }
        let (text, color, strong) = status_text(app, palette(ui.ctx()), id);
        let w = (ui.available_width() - 36.0).max(10.0);
        let f = if strong {
            font_bold(FS_SMALL + 1.0)
        } else {
            font(FS_SMALL + 1.0)
        };
        let t = widgets::elide(ui, &text, f.clone(), w - 8.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
        ui.painter().text(
            pos2(r.left() + 6.0, r.center().y),
            Align2::LEFT_CENTER,
            t,
            f,
            color,
        );
        let resp = widgets::icon_button_sized(
            ui,
            ph::DOTS_THREE_OUTLINE,
            app.t(T::MoreActions),
            30.0,
            false,
        );
        egui::Popup::menu(&resp).width(230.0).show(|ui| {
            actions_menu(app, ui, id, &ctx);
        });
    });
}

// ---------------------------------------------------------------------- mini

fn mini(app: &mut PocketApp, ui: &mut Ui, id: &str, rect: Rect) {
    let p = palette(ui.ctx());
    let ctx = ui.ctx().clone();
    let status_h = 22.0;
    let ppp = ctx.pixels_per_point();
    let board_avail = Rect::from_min_max(
        rect.min + vec2(2.0, 2.0),
        pos2(rect.right() - 2.0, rect.bottom() - status_h - 2.0),
    );
    let b = board::fit_board(board_avail, ppp);
    draw_board(app, ui, id, b);
    // Status strip: turn dot · status · clocks
    let strip = Rect::from_min_max(
        pos2(rect.left() + 6.0, rect.bottom() - status_h),
        pos2(rect.right() - 6.0, rect.bottom()),
    );
    let (text, color, strong) = status_text(app, palette(ui.ctx()), id);
    let me = app.store.me_id().to_string();
    let mut clocks = String::new();
    if let Some(gv) = app.store.games.get(id)
        && gv.state.clock.is_some()
    {
        let mine = gv.my_color(&me).unwrap_or(Color::White);
        let a = gv.remaining_ms(mine).map(format_clock).unwrap_or_default();
        let b_ = gv
            .remaining_ms(mine.opposite())
            .map(format_clock)
            .unwrap_or_default();
        clocks = format!("{a} · {b_}");
    }
    let mut x = strip.left();
    if strong {
        ui.painter()
            .circle_filled(pos2(x + 4.0, strip.center().y), 4.0, color);
        x += 14.0;
    }
    let cw = if clocks.is_empty() {
        0.0
    } else {
        ui.painter()
            .layout_no_wrap(clocks.clone(), font_bold(FS_SMALL), p.text)
            .size()
            .x
            + 8.0
    };
    let t = widgets::elide(
        ui,
        &text,
        font(FS_SMALL),
        (strip.right() - x - cw).max(10.0),
    );
    ui.painter().text(
        pos2(x, strip.center().y),
        Align2::LEFT_CENTER,
        t,
        font(FS_SMALL),
        if strong { color } else { p.muted },
    );
    if !clocks.is_empty() {
        ui.painter().text(
            pos2(strip.right(), strip.center().y),
            Align2::RIGHT_CENTER,
            clocks,
            font_bold(FS_SMALL),
            p.text,
        );
    }
    // Hover toolbar (hidden unless the pointer is over the window).
    let hovering = ctx.input(|i| i.pointer.has_pointer()) && ui.rect_contains_pointer(rect);
    let popup_open = egui::Popup::is_any_open(&ctx);
    if hovering || popup_open || has_incoming_offer(app, id) {
        let bar = Rect::from_min_size(pos2(b.right() - 70.0, b.top() + 4.0), vec2(66.0, 30.0));
        ui.painter().rect_filled(
            bar,
            CornerRadius::same(R_CONTROL),
            p.surface.gamma_multiply(0.92),
        );
        let mut bui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bar.shrink(1.0))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        bui.spacing_mut().item_spacing.x = 2.0;
        if widgets::icon_button_sized(
            &mut bui,
            ph::ARROWS_OUT_SIMPLE,
            app.t(T::ViewCompact),
            30.0,
            false,
        )
        .clicked()
        {
            app.set_view_mode(&ctx, ViewMode::Compact);
        }
        let resp = widgets::icon_button_sized(
            &mut bui,
            ph::DOTS_THREE_OUTLINE,
            app.t(T::MoreActions),
            30.0,
            has_incoming_offer(app, id),
        );
        egui::Popup::menu(&resp).width(230.0).show(|ui| {
            offers(app, ui, id);
            actions_menu(app, ui, id, &ctx);
        });
    }
}

// ---------------------------------------------------------------------- pieces of UI

fn has_incoming_offer(app: &PocketApp, id: &str) -> bool {
    let me = app.store.me_id();
    let Some(gv) = app.store.games.get(id) else {
        return false;
    };
    let Some(c) = gv.my_color(me) else {
        return false;
    };
    let opp = c.opposite();
    (gv.is_active() && gv.state.draw_offer == Some(opp))
        || (!gv.is_active()
            && gv.state.rematch_offer == Some(opp)
            && gv.state.rematch_game.is_none())
}

/// Incoming draw / rematch offer with accept/decline.
fn offers(app: &mut PocketApp, ui: &mut Ui, id: &str) {
    if !has_incoming_offer(app, id) {
        return;
    }
    let p = palette(ui.ctx());
    let me = app.store.me_id().to_string();
    let Some(gv) = app.store.games.get(id) else {
        return;
    };
    let name = gv.opponent(&me).name.clone();
    let draw = gv.is_active();
    let text = if draw {
        fmt(app.t(T::OpponentOffersDraw), &[&name])
    } else {
        fmt(app.t(T::OpponentOffersRematch), &[&name])
    };
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, CONTROL_H), Sense::hover());
    ui.painter()
        .rect_filled(r, CornerRadius::same(R_CONTROL), p.accent_soft);
    let mut oui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(r.shrink2(vec2(6.0, 1.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    oui.spacing_mut().item_spacing.x = 2.0;
    let tw = (r.width() - 12.0 - 64.0).max(10.0);
    let t = widgets::elide(&oui, &text, font(FS_SMALL + 1.0), tw);
    let (tr_, _) = oui.allocate_exact_size(vec2(tw, 28.0), Sense::hover());
    oui.painter().text(
        pos2(tr_.left(), tr_.center().y),
        Align2::LEFT_CENTER,
        t,
        font(FS_SMALL + 1.0),
        p.text,
    );
    let gid = id.to_string();
    if widgets::icon_button_sized(&mut oui, ph::CHECK, app.t(T::Accept), 30.0, true).clicked() {
        let cmd = if draw {
            Command::AcceptDraw {
                game_id: gid.clone(),
            }
        } else {
            Command::Rematch {
                game_id: gid.clone(),
            }
        };
        app.game_cmd(&gid, cmd);
    }
    if widgets::icon_button_sized(&mut oui, ph::X, app.t(T::Decline), 30.0, false).clicked() {
        let cmd = if draw {
            Command::DeclineDraw {
                game_id: gid.clone(),
            }
        } else {
            Command::DeclineRematch {
                game_id: gid.clone(),
            }
        };
        app.game_cmd(&gid, cmd);
    }
    ui.add_space(4.0);
}

fn moves_list(app: &mut PocketApp, ui: &mut Ui, id: &str, height: f32) {
    let p = palette(ui.ctx());
    let Some(gv) = app.store.games.get(id) else {
        return;
    };
    let moves: Vec<String> = gv.display.moves().iter().map(|m| m.san.clone()).collect();
    let shown = gv.shown_ply();
    let live = gv.view_ply.is_none();
    let mut clicked: Option<usize> = None;
    let w = ui.available_width();
    egui::ScrollArea::vertical()
        .id_salt(("moves", id))
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink([false, false])
        .stick_to_bottom(live)
        .show(ui, |ui| {
            ui.set_width(w);
            if moves.is_empty() {
                widgets::small(ui, app.t(T::NoMovesYet));
            }
            let row_h = 24.0;
            let num_w = 32.0;
            let cell_w = ((w - num_w - 8.0) / 2.0).max(30.0);
            for (i, pair) in moves.chunks(2).enumerate() {
                let (row, _) = ui.allocate_exact_size(vec2(w, row_h), Sense::hover());
                if i % 2 == 1 {
                    ui.painter().rect_filled(
                        row,
                        CornerRadius::same(4),
                        p.surface_alt.gamma_multiply(0.5),
                    );
                }
                ui.painter().text(
                    pos2(row.left() + 6.0, row.center().y),
                    Align2::LEFT_CENTER,
                    format!("{}.", i + 1),
                    font(FS_SMALL),
                    p.faint,
                );
                for (j, san) in pair.iter().enumerate() {
                    let ply = i * 2 + j + 1;
                    let cell = Rect::from_min_size(
                        pos2(row.left() + num_w + j as f32 * cell_w, row.top()),
                        vec2(cell_w, row_h),
                    );
                    let resp = ui.interact(cell, ui.scope_id().with(("mv", ply)), Sense::click());
                    let current = ply == shown;
                    if current {
                        ui.painter().rect_filled(
                            cell.shrink2(vec2(2.0, 2.0)),
                            CornerRadius::same(4),
                            p.accent_soft,
                        );
                    } else if resp.hovered() {
                        ui.painter().rect_filled(
                            cell.shrink2(vec2(2.0, 2.0)),
                            CornerRadius::same(4),
                            p.surface_alt,
                        );
                    }
                    ui.painter().text(
                        pos2(cell.left() + 6.0, cell.center().y),
                        Align2::LEFT_CENTER,
                        san,
                        if current {
                            font_bold(FS_BODY - 1.0)
                        } else {
                            font(FS_BODY - 1.0)
                        },
                        if current { p.accent } else { p.text },
                    );
                    if resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        clicked = Some(ply);
                    }
                }
            }
        });
    if let Some(ply) = clicked
        && let Some(gv) = app.store.games.get_mut(id)
    {
        gv.view_ply = if ply >= gv.display.ply() {
            None
        } else {
            Some(ply)
        };
        gv.anim = None;
    }
}

fn nav_buttons(app: &mut PocketApp, ui: &mut Ui, id: &str, size: f32, all: bool) {
    use crate::settings::HotkeyAction as H;
    let ctx = ui.ctx().clone();
    let items: &[(&str, T, H)] = if all {
        &[
            (ph::CARET_DOUBLE_LEFT, T::HkFirst, H::FirstMove),
            (ph::CARET_LEFT, T::HkPrev, H::PrevMove),
            (ph::CARET_RIGHT, T::HkNext, H::NextMove),
            (ph::CARET_DOUBLE_RIGHT, T::HkLast, H::LastMove),
        ]
    } else {
        &[
            (ph::CARET_LEFT, T::HkPrev, H::PrevMove),
            (ph::CARET_RIGHT, T::HkNext, H::NextMove),
        ]
    };
    for (icon, label, action) in items {
        if widgets::icon_button_sized(ui, icon, app.t(*label), size, false).clicked() {
            app.run_action(&ctx, *action);
        }
    }
    let _ = id;
}

fn nav_row(app: &mut PocketApp, ui: &mut Ui, id: &str) {
    let ctx = ui.ctx().clone();
    let p = palette(&ctx);
    let browsing = app
        .store
        .games
        .get(id)
        .is_some_and(|g| g.view_ply.is_some());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        nav_buttons(app, ui, id, CONTROL_H, true);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::icon_button(ui, ph::ARROWS_DOWN_UP, app.t(T::FlipBoard)).clicked() {
                app.flip(id);
            }
            if crate::MOBILE {
                draw_toggle(app, ui, CONTROL_H);
            }
            if browsing {
                let r = widgets::icon_button(ui, ph::BROADCAST, app.t(T::BackToLive));
                ui.painter()
                    .circle_filled(r.rect.right_top() + vec2(-6.0, 6.0), 3.0, p.accent);
                if r.clicked() {
                    app.run_action(&ctx, crate::settings::HotkeyAction::LastMove);
                }
            }
        });
    });
}

/// Phone: switches the board between moving pieces and drawing marks/arrows.
fn draw_toggle(app: &mut PocketApp, ui: &mut Ui, size: f32) {
    let on = app.ui.draw_mode;
    if widgets::icon_button_sized(ui, ph::PENCIL_SIMPLE, app.t(T::DrawOnBoard), size, on).clicked()
    {
        app.ui.draw_mode = !on;
    }
}

fn action_buttons(app: &mut PocketApp, ui: &mut Ui, id: &str) {
    let ctx = ui.ctx().clone();
    let me = app.store.me_id().to_string();
    let Some(gv) = app.store.games.get(id) else {
        return;
    };
    let my = gv.my_color(&me);
    let active = gv.is_active();
    let draw_offer = gv.state.draw_offer;
    let rematch_offer = gv.state.rematch_offer;
    let rematch_game = gv.state.rematch_game.clone();
    let claim = active && gv.game.claimable_draw().is_some();
    let gid = id.to_string();
    let w = ui.available_width();
    let half = (w - SP_S) / 2.0;
    ui.horizontal(|ui| {
        if active && my.is_some() {
            if claim {
                if widgets::button_ex(
                    ui,
                    Kind::Secondary,
                    Some(ph::SCALES),
                    app.t(T::ClaimDraw),
                    Some(half),
                    true,
                )
                .clicked()
                {
                    app.game_cmd(
                        &gid,
                        Command::ClaimDraw {
                            game_id: gid.clone(),
                        },
                    );
                }
            } else {
                let offered = draw_offer == my;
                let label = if offered {
                    app.t(T::DrawOffered)
                } else {
                    app.t(T::DrawShort)
                };
                if widgets::button_ex(
                    ui,
                    Kind::Secondary,
                    Some(ph::HANDSHAKE),
                    label,
                    Some(half),
                    !offered,
                )
                .on_hover_text(app.t(T::OfferDraw))
                .clicked()
                {
                    app.game_cmd(
                        &gid,
                        Command::OfferDraw {
                            game_id: gid.clone(),
                        },
                    );
                }
            }
            if widgets::button_ex(
                ui,
                Kind::Secondary,
                Some(ph::FLAG),
                app.t(T::Resign),
                Some(half),
                true,
            )
            .clicked()
            {
                if app.settings.confirm_resign {
                    app.ui.confirm_resign = Some(gid.clone());
                } else {
                    app.game_cmd(
                        &gid,
                        Command::Resign {
                            game_id: gid.clone(),
                        },
                    );
                }
            }
        } else if !active && my.is_some() {
            if let Some(ng) = rematch_game.clone() {
                if widgets::button_ex(
                    ui,
                    Kind::Primary,
                    Some(ph::ARROW_RIGHT),
                    app.t(T::OpenRematch),
                    Some(w),
                    true,
                )
                .clicked()
                {
                    app.open_game(&ng);
                }
            } else {
                let offered = rematch_offer == my;
                let label = if offered {
                    app.t(T::RematchOffered)
                } else {
                    app.t(T::Rematch)
                };
                if widgets::button_ex(
                    ui,
                    Kind::Primary,
                    Some(ph::ARROWS_CLOCKWISE),
                    label,
                    Some(w),
                    !offered,
                )
                .clicked()
                {
                    app.game_cmd(
                        &gid,
                        Command::Rematch {
                            game_id: gid.clone(),
                        },
                    );
                }
            }
        }
    });
    ui.horizontal(|ui| {
        let third = if crate::MOBILE {
            (w - SP_S) / 2.0
        } else {
            (w - 2.0 * SP_S) / 3.0
        };
        if widgets::button_ex(ui, Kind::Ghost, Some(ph::COPY), "FEN", Some(third), true)
            .on_hover_text(app.t(T::CopyFen))
            .clicked()
        {
            copy_fen(app, &ctx, id);
        }
        if widgets::button_ex(ui, Kind::Ghost, Some(ph::COPY), "PGN", Some(third), true)
            .on_hover_text(app.t(T::CopyPgn))
            .clicked()
        {
            copy_pgn(app, &ctx, id);
        }
        // Phones have no user-visible Downloads folder for apps; copying covers sharing there.
        if !crate::MOBILE
            && widgets::button_ex(
                ui,
                Kind::Ghost,
                Some(ph::DOWNLOAD_SIMPLE),
                "PGN",
                Some(third),
                true,
            )
            .on_hover_text(app.t(T::SavePgn))
            .clicked()
        {
            app.save_pgn(id);
        }
    });
}

fn copy_fen(app: &mut PocketApp, ctx: &egui::Context, id: &str) {
    if let Some(gv) = app.store.games.get(id) {
        let fen = gv.display.fen_at(gv.shown_ply());
        app.copy(ctx, fen);
    }
}

fn copy_pgn(app: &mut PocketApp, ctx: &egui::Context, id: &str) {
    if let Some(gv) = app.store.games.get(id) {
        let pgn = app.pgn(gv);
        app.copy(ctx, pgn);
    }
}

/// Everything from the side panel, as a popup menu (compact & mini).
fn actions_menu(app: &mut PocketApp, ui: &mut Ui, id: &str, ctx: &egui::Context) {
    use super::menu_item;
    let me = app.store.me_id().to_string();
    let Some(gv) = app.store.games.get(id) else {
        return;
    };
    let my = gv.my_color(&me);
    let active = gv.is_active();
    let draw_offer = gv.state.draw_offer;
    let rematch_offer = gv.state.rematch_offer;
    let rematch_game = gv.state.rematch_game.clone();
    let claim = active && gv.game.claimable_draw().is_some();
    let gid = id.to_string();
    if active && my.is_some() {
        if claim && menu_item(ui, ph::SCALES, app.t(T::ClaimDraw), false) {
            app.game_cmd(
                &gid,
                Command::ClaimDraw {
                    game_id: gid.clone(),
                },
            );
            ui.close();
        }
        if draw_offer != my && !claim && menu_item(ui, ph::HANDSHAKE, app.t(T::OfferDraw), false) {
            app.game_cmd(
                &gid,
                Command::OfferDraw {
                    game_id: gid.clone(),
                },
            );
            ui.close();
        }
        if menu_item(ui, ph::FLAG, app.t(T::Resign), false) {
            if app.settings.confirm_resign {
                app.ui.confirm_resign = Some(gid.clone());
            } else {
                app.game_cmd(
                    &gid,
                    Command::Resign {
                        game_id: gid.clone(),
                    },
                );
            }
            ui.close();
        }
    } else if my.is_some() {
        if let Some(ng) = rematch_game {
            if menu_item(ui, ph::ARROW_RIGHT, app.t(T::OpenRematch), false) {
                app.open_game(&ng);
                ui.close();
            }
        } else if rematch_offer != my
            && menu_item(ui, ph::ARROWS_CLOCKWISE, app.t(T::Rematch), false)
        {
            app.game_cmd(
                &gid,
                Command::Rematch {
                    game_id: gid.clone(),
                },
            );
            ui.close();
        }
    }
    if menu_item(ui, ph::ARROWS_DOWN_UP, app.t(T::FlipBoard), false) {
        app.flip(id);
        ui.close();
    }
    if menu_item(ui, ph::COPY, app.t(T::CopyFen), false) {
        copy_fen(app, ctx, id);
        ui.close();
    }
    if menu_item(ui, ph::COPY, app.t(T::CopyPgn), false) {
        copy_pgn(app, ctx, id);
        ui.close();
    }
    if !crate::MOBILE && menu_item(ui, ph::DOWNLOAD_SIMPLE, app.t(T::SavePgn), false) {
        app.save_pgn(id);
        ui.close();
    }
    if !crate::MOBILE {
        ui.separator();
        super::view_menu_items(app, ui, ctx);
    }
}
