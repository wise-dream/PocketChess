//! Screens and layout.

pub mod friends;
pub mod game;
pub mod games;
pub mod home;
pub mod onboarding;
pub mod rooms;
pub mod settings_ui;
pub mod widgets;

use crate::app::{PocketApp, Screen, ToastKind};
use crate::i18n::{T, fmt};
use crate::net::ConnState;
use crate::settings::ViewMode;
use crate::theme::{FS_BODY, FS_SMALL, R_CONTROL, SP_L, SP_M, SP_S, font, font_bold, palette};
use egui::{Align2, Color32, CornerRadius, Rect, Sense, Ui, vec2};
use egui_phosphor::regular as ph;

pub const SIDEBAR_WIDE: f32 = 200.0;
pub const SIDEBAR_RAIL: f32 = 56.0;
pub const TOPBAR_H: f32 = 40.0;

/// The layout actually used for the current window size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chrome {
    /// Sidebar navigation (full mode, wide enough).
    Sidebar { wide: bool },
    /// Slim top bar (compact mode, or full mode in a narrow window).
    TopBar,
    /// Game screen in compact mode: navigation lives in the game's own control row.
    GameCompact,
    /// No chrome at all (mini mode on the game screen).
    None,
}

pub fn chrome_for(mode: ViewMode, size: egui::Vec2, on_game: bool) -> Chrome {
    match mode {
        ViewMode::Full if size.x >= 600.0 && size.y >= 360.0 => Chrome::Sidebar {
            wide: size.x >= 940.0,
        },
        ViewMode::Mini if on_game => Chrome::None,
        ViewMode::Compact if on_game => Chrome::GameCompact,
        _ => Chrome::TopBar,
    }
}

pub fn nav_items() -> [(Screen, &'static str, T); 6] {
    [
        (Screen::Home, ph::HOUSE, T::NavHome),
        (Screen::Rooms, ph::DOOR_OPEN, T::NavPlay),
        (Screen::Games, ph::CHECKERBOARD, T::NavGames),
        (Screen::Friends, ph::USERS, T::NavFriends),
        (Screen::History, ph::CLOCK_COUNTER_CLOCKWISE, T::NavHistory),
        (Screen::Settings, ph::GEAR_SIX, T::NavSettings),
    ]
}

fn nav_group(s: &Screen) -> Screen {
    match s {
        Screen::CreateRoom => Screen::Rooms,
        Screen::Game(_) => Screen::Games,
        s => s.clone(),
    }
}

pub fn root(app: &mut PocketApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let p = palette(&ctx);
    let screen_rect = ui.max_rect();
    ui.painter().rect_filled(screen_rect, 0.0, p.bg);
    // Phones: keep clear of the status bar, navigation bar, cutouts and the keyboard.
    let ppp = ctx.pixels_per_point();
    let [t, r, b, l] = crate::platform::safe_insets_px().map(|v| v / ppp);
    let safe = Rect::from_min_max(screen_rect.min + vec2(l, t), screen_rect.max - vec2(r, b));
    if safe != screen_rect {
        // System bar icons are white: give them a dark backdrop in both themes.
        let bar = Color32::from_rgb(0x16, 0x17, 0x19);
        let painter = ui.painter();
        painter.rect_filled(
            Rect::from_min_max(screen_rect.min, egui::pos2(screen_rect.max.x, safe.min.y)),
            0.0,
            bar,
        );
        painter.rect_filled(
            Rect::from_min_max(egui::pos2(screen_rect.min.x, safe.max.y), screen_rect.max),
            0.0,
            bar,
        );
    }
    if crate::MOBILE && ctx.egui_wants_keyboard_input() {
        // The keyboard slides in without a resize event: re-read the insets shortly.
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
    let mut sui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(safe)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    sui.set_clip_rect(safe);
    root_inner(app, &mut sui);
}

fn root_inner(app: &mut PocketApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    app.handle_hotkeys(&ctx);
    let full = ui.max_rect();

    if app.ui.screen == Screen::Onboarding {
        onboarding::show(app, ui);
        toasts(app, ui);
        return;
    }

    let on_game = matches!(app.ui.screen, Screen::Game(_));
    let chrome = chrome_for(app.settings.view_mode, full.size(), on_game);
    let content = match chrome {
        Chrome::Sidebar { wide } => {
            let w = if wide { SIDEBAR_WIDE } else { SIDEBAR_RAIL };
            let side = Rect::from_min_size(full.min, vec2(w, full.height()));
            sidebar(app, ui, side, wide);
            Rect::from_min_max(full.min + vec2(w, 0.0), full.max)
        }
        Chrome::TopBar => {
            let bar = Rect::from_min_size(full.min, vec2(full.width(), TOPBAR_H));
            top_bar(app, ui, bar);
            Rect::from_min_max(full.min + vec2(0.0, TOPBAR_H), full.max)
        }
        Chrome::None | Chrome::GameCompact => full,
    };

    let mut cui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(content)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    cui.set_clip_rect(content);
    let screen = app.ui.screen.clone();
    match screen {
        Screen::Game(id) => game::show(app, &mut cui, &id, chrome),
        s => scroll_page(app, &mut cui, chrome, |app, ui| match s {
            Screen::Home => home::show(app, ui),
            Screen::Rooms => rooms::show(app, ui),
            Screen::CreateRoom => rooms::create(app, ui),
            Screen::Games => games::active(app, ui),
            Screen::History => games::history(app, ui),
            Screen::Friends => friends::show(app, ui),
            Screen::Settings => settings_ui::show(app, ui),
            Screen::Onboarding | Screen::Game(_) => {}
        }),
    }

    dialogs(app, ui);
    toasts(app, ui);
}

/// Scrollable page with a centred column of limited width.
fn scroll_page(
    app: &mut PocketApp,
    ui: &mut Ui,
    chrome: Chrome,
    add: impl FnOnce(&mut PocketApp, &mut Ui),
) {
    let pad = if chrome == Chrome::TopBar && ui.available_width() < 420.0 {
        SP_M
    } else {
        SP_L + 4.0
    };
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let avail = ui.available_width();
            let col = (avail - 2.0 * pad).clamp(200.0, 760.0);
            let side = ((avail - col) / 2.0).max(pad);
            ui.add_space(pad);
            ui.horizontal(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(col);
                    ui.set_max_width(col);
                    add(app, ui);
                    ui.add_space(pad);
                });
            });
        });
}

pub fn conn_color(app: &PocketApp, p: &crate::theme::Palette) -> Color32 {
    match app.conn {
        ConnState::Connected => p.success,
        ConnState::Connecting => p.warning,
        ConnState::Waiting { .. } | ConnState::Idle => p.danger,
    }
}

pub fn conn_text(app: &PocketApp) -> String {
    match &app.conn {
        ConnState::Connected => app.t(T::ConnConnected).into(),
        ConnState::Connecting => app.t(T::ConnConnecting).into(),
        ConnState::Idle => app.t(T::Offline).into(),
        ConnState::Waiting { retry_at, .. } => {
            let s = retry_at
                .saturating_duration_since(std::time::Instant::now())
                .as_secs()
                + 1;
            fmt(app.t(T::ConnRetrying), &[&s.to_string()])
        }
    }
}

fn sidebar(app: &mut PocketApp, ui: &mut Ui, rect: Rect, wide: bool) {
    let p = palette(ui.ctx());
    ui.painter().rect_filled(rect, 0.0, p.surface);
    ui.painter().vline(
        rect.right() - 0.5,
        rect.y_range(),
        egui::Stroke::new(1.0, p.border),
    );
    let mut sui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(SP_S, SP_M)))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    // Brand
    let (brand, _) = sui.allocate_exact_size(vec2(sui.available_width(), 36.0), Sense::hover());
    let icon_c = egui::pos2(brand.left() + 20.0, brand.center().y);
    sui.painter().rect_filled(
        Rect::from_center_size(icon_c, vec2(28.0, 28.0)),
        CornerRadius::same(7),
        p.accent,
    );
    sui.painter().text(
        icon_c,
        Align2::CENTER_CENTER,
        ph::HORSE,
        crate::theme::icon_font(18.0),
        p.on_accent,
    );
    if wide {
        sui.painter().text(
            egui::pos2(brand.left() + 42.0, brand.center().y),
            Align2::LEFT_CENTER,
            "Pocket Chess",
            font_bold(FS_BODY + 1.0),
            p.text,
        );
    }
    sui.add_space(SP_M);
    let current = nav_group(&app.ui.screen);
    let me = app.store.me_id().to_string();
    let my_turn = app
        .store
        .active
        .iter()
        .filter(|g| crate::app::SummaryExt::color_of_summary(*g, &me) == Some(g.side_to_move()))
        .count();
    let invites = app.store.invites().len()
        + app
            .store
            .friends
            .friends
            .iter()
            .filter(|f| f.state == protocol::FriendState::Incoming)
            .count();
    for (screen, icon, label) in nav_items() {
        let badge = match screen {
            Screen::Games => my_turn,
            Screen::Friends | Screen::Home if screen == Screen::Friends => invites,
            _ => 0,
        };
        let active = current == screen;
        let (r, resp) = sui.allocate_exact_size(vec2(sui.available_width(), 36.0), Sense::click());
        let name = app.t(label);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, name));
        let bg = if active {
            p.accent_soft
        } else if resp.hovered() {
            p.surface_alt
        } else {
            Color32::TRANSPARENT
        };
        sui.painter()
            .rect_filled(r, CornerRadius::same(R_CONTROL), bg);
        let fg = if active { p.accent } else { p.muted };
        let ic = egui::pos2(r.left() + 20.0, r.center().y);
        sui.painter().text(
            ic,
            Align2::CENTER_CENTER,
            icon,
            crate::theme::icon_font(19.0),
            if active {
                p.accent
            } else {
                p.text.gamma_multiply(0.85)
            },
        );
        if wide {
            sui.painter().text(
                egui::pos2(r.left() + 42.0, r.center().y),
                Align2::LEFT_CENTER,
                app.t(label),
                if active {
                    font_bold(FS_BODY)
                } else {
                    font(FS_BODY)
                },
                if active { p.accent } else { p.text },
            );
        }
        let _ = fg;
        if badge > 0 {
            let c = if wide {
                egui::pos2(r.right() - 16.0, r.center().y)
            } else {
                egui::pos2(r.left() + 30.0, r.top() + 9.0)
            };
            sui.painter().circle_filled(c, 8.0, p.accent);
            sui.painter().text(
                c,
                Align2::CENTER_CENTER,
                badge.min(9).to_string(),
                font_bold(10.0),
                p.on_accent,
            );
        }
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let resp = if wide {
            resp
        } else {
            resp.on_hover_text(app.t(label))
        };
        if resp.clicked() {
            app.nav(screen);
        }
    }
    // Footer: connection + view controls
    let footer_h = if wide { 76.0 } else { 112.0 };
    let footer = Rect::from_min_max(
        egui::pos2(rect.left() + SP_S, rect.bottom() - footer_h),
        egui::pos2(rect.right() - SP_S, rect.bottom() - SP_S),
    );
    let mut fui = sui.new_child(
        egui::UiBuilder::new()
            .max_rect(footer)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    let ctx = ui.ctx().clone();
    if wide {
        fui.horizontal(|ui| {
            ui.add_space(6.0);
            widgets::dot(ui, conn_color(app, p), 8.0);
            let t = conn_text(app);
            widgets::small(ui, &t);
        });
        fui.horizontal(|ui| view_buttons(app, ui, &ctx));
    } else {
        fui.vertical_centered(|ui| {
            widgets::dot(ui, conn_color(app, p), 8.0).on_hover_text(conn_text(app));
            view_buttons_vertical(app, ui, &ctx);
        });
    }
}

fn view_buttons(app: &mut PocketApp, ui: &mut Ui, ctx: &egui::Context) {
    if crate::MOBILE {
        return;
    }
    if widgets::icon_button_sized(ui, ph::ARROWS_IN, app.t(T::ViewCompact), 30.0, false).clicked() {
        app.set_view_mode(ctx, ViewMode::Compact);
    }
    if widgets::icon_button_sized(ui, ph::PICTURE_IN_PICTURE, app.t(T::ViewMini), 30.0, false)
        .clicked()
    {
        app.set_view_mode(ctx, ViewMode::Mini);
    }
    if app.can_pin()
        && widgets::icon_button_sized(
            ui,
            ph::PUSH_PIN,
            app.t(T::AlwaysOnTop),
            30.0,
            app.settings.always_on_top,
        )
        .clicked()
    {
        app.toggle_on_top();
    }
}

fn view_buttons_vertical(app: &mut PocketApp, ui: &mut Ui, ctx: &egui::Context) {
    if crate::MOBILE {
        return;
    }
    if widgets::icon_button_sized(ui, ph::ARROWS_IN, app.t(T::ViewCompact), 30.0, false).clicked() {
        app.set_view_mode(ctx, ViewMode::Compact);
    }
    if app.can_pin()
        && widgets::icon_button_sized(
            ui,
            ph::PUSH_PIN,
            app.t(T::AlwaysOnTop),
            30.0,
            app.settings.always_on_top,
        )
        .clicked()
    {
        app.toggle_on_top();
    }
}

/// Slim bar: back · title · connection · menu.
fn top_bar(app: &mut PocketApp, ui: &mut Ui, rect: Rect) {
    let p = palette(ui.ctx());
    let ctx = ui.ctx().clone();
    ui.painter().rect_filled(rect, 0.0, p.surface);
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        egui::Stroke::new(1.0, p.border),
    );
    let mut bui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(6.0, 4.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let can_back = app.ui.screen != Screen::Home;
    if can_back {
        if widgets::icon_button_sized(&mut bui, ph::CARET_LEFT, app.t(T::Back), 30.0, false)
            .clicked()
        {
            app.back();
        }
    } else {
        let (r, _) = bui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
        bui.painter().rect_filled(
            Rect::from_center_size(r.center(), vec2(24.0, 24.0)),
            CornerRadius::same(6),
            p.accent,
        );
        bui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            ph::HORSE,
            crate::theme::icon_font(15.0),
            p.on_accent,
        );
    }
    let title = screen_title(app);
    let right_w = 30.0 * 2.0 + SP_S * 2.0 + 10.0;
    let avail = (bui.available_width() - right_w).max(20.0);
    let text = widgets::elide(&bui, &title, font_bold(FS_BODY), avail);
    let (tr_, _) = bui.allocate_exact_size(vec2(avail, 30.0), Sense::hover());
    bui.painter().text(
        egui::pos2(tr_.left() + 4.0, tr_.center().y),
        Align2::LEFT_CENTER,
        text,
        font_bold(FS_BODY),
        p.text,
    );
    bui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let resp = widgets::icon_button_sized(ui, ph::LIST, app.t(T::MoreActions), 30.0, false);
        egui::Popup::menu(&resp).width(220.0).show(|ui| {
            main_menu(app, ui, &ctx);
        });
        widgets::dot(ui, conn_color(app, p), 8.0).on_hover_text(conn_text(app));
    });
}

fn screen_title(app: &PocketApp) -> String {
    match &app.ui.screen {
        Screen::Home => app.t(T::AppName).into(),
        Screen::Rooms => app.t(T::NavPlay).into(),
        Screen::CreateRoom => app.t(T::NewRoomTitle).into(),
        Screen::Games => app.t(T::NavGames).into(),
        Screen::Friends => app.t(T::NavFriends).into(),
        Screen::History => app.t(T::NavHistory).into(),
        Screen::Settings => app.t(T::NavSettings).into(),
        Screen::Onboarding => app.t(T::AppName).into(),
        Screen::Game(id) => match app.store.games.get(id) {
            // Players are shown right below; the title carries game details instead.
            Some(gv) => {
                let tc = gv
                    .state
                    .time
                    .map(|t| t.label())
                    .unwrap_or_else(|| "∞".into());
                format!(
                    "{tc} · {}",
                    fmt(
                        app.t(T::MoveNumber),
                        &[&(gv.display.ply() / 2 + 1).to_string()]
                    )
                )
            }
            None => app.t(T::Loading).into(),
        },
    }
}

pub fn menu_item(ui: &mut Ui, icon: &str, text: &str, active: bool) -> bool {
    let p = palette(ui.ctx());
    let (r, resp) =
        ui.allocate_exact_size(vec2(ui.available_width().max(180.0), 30.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, text));
    if resp.hovered() {
        ui.painter()
            .rect_filled(r, CornerRadius::same(R_CONTROL), p.surface_alt);
    }
    let fg = if active { p.accent } else { p.text };
    ui.painter().text(
        egui::pos2(r.left() + 16.0, r.center().y),
        Align2::CENTER_CENTER,
        icon,
        crate::theme::icon_font(16.0),
        fg,
    );
    ui.painter().text(
        egui::pos2(r.left() + 34.0, r.center().y),
        Align2::LEFT_CENTER,
        text,
        font(FS_BODY),
        fg,
    );
    if active {
        ui.painter().text(
            egui::pos2(r.right() - 10.0, r.center().y),
            Align2::RIGHT_CENTER,
            ph::CHECK,
            crate::theme::icon_font(14.0),
            p.accent,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

pub fn main_menu(app: &mut PocketApp, ui: &mut Ui, ctx: &egui::Context) {
    let current = nav_group(&app.ui.screen);
    for (screen, icon, label) in nav_items() {
        if menu_item(ui, icon, app.t(label), current == screen) {
            app.nav(screen);
            ui.close();
        }
    }
    if !crate::MOBILE {
        ui.separator();
        view_menu_items(app, ui, ctx);
    }
}

pub fn view_menu_items(app: &mut PocketApp, ui: &mut Ui, ctx: &egui::Context) {
    if crate::MOBILE {
        return;
    }
    let m = app.settings.view_mode;
    if menu_item(ui, ph::ARROWS_OUT, app.t(T::ViewFull), m == ViewMode::Full) {
        app.set_view_mode(ctx, ViewMode::Full);
        ui.close();
    }
    if menu_item(
        ui,
        ph::ARROWS_IN,
        app.t(T::ViewCompact),
        m == ViewMode::Compact,
    ) {
        app.set_view_mode(ctx, ViewMode::Compact);
        ui.close();
    }
    if menu_item(
        ui,
        ph::PICTURE_IN_PICTURE,
        app.t(T::ViewMini),
        m == ViewMode::Mini,
    ) {
        app.set_view_mode(ctx, ViewMode::Mini);
        ui.close();
    }
    if app.can_pin()
        && menu_item(
            ui,
            ph::PUSH_PIN,
            app.t(T::AlwaysOnTop),
            app.settings.always_on_top,
        )
    {
        app.toggle_on_top();
        ui.close();
    }
}

fn dialogs(app: &mut PocketApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    if let Some(gid) = app.ui.confirm_resign.clone() {
        let mut close = false;
        let mut resign = false;
        let modal = egui::Modal::new(egui::Id::unique("confirm-resign")).show(&ctx, |ui| {
            ui.set_width(260.0_f32.min(ctx.content_rect().width() - 48.0));
            widgets::title(ui, app.t(T::ConfirmResign));
            ui.add_space(SP_M);
            ui.horizontal(|ui| {
                if widgets::button_ex(
                    ui,
                    widgets::Kind::Danger,
                    Some(ph::FLAG),
                    app.t(T::Resign),
                    None,
                    true,
                )
                .clicked()
                {
                    resign = true;
                }
                if widgets::secondary(ui, app.t(T::Cancel)).clicked() {
                    close = true;
                }
            });
        });
        if modal.should_close() {
            close = true;
        }
        if resign {
            app.game_cmd(
                &gid,
                protocol::Command::Resign {
                    game_id: gid.clone(),
                },
            );
            close = true;
        }
        if close {
            app.ui.confirm_resign = None;
        }
    }
    if app.ui.confirm_signout {
        let mut close = false;
        let mut go = false;
        let modal = egui::Modal::new(egui::Id::unique("confirm-signout")).show(&ctx, |ui| {
            ui.set_width(300.0_f32.min(ctx.content_rect().width() - 48.0));
            widgets::title(ui, app.t(T::SignOut));
            ui.add_space(SP_S);
            widgets::muted(ui, app.t(T::SignOutWarn));
            ui.add_space(SP_M);
            ui.horizontal(|ui| {
                if widgets::button_ex(
                    ui,
                    widgets::Kind::Danger,
                    None,
                    app.t(T::SignOut),
                    None,
                    true,
                )
                .clicked()
                {
                    go = true;
                }
                if widgets::secondary(ui, app.t(T::Cancel)).clicked() {
                    close = true;
                }
            });
        });
        if modal.should_close() {
            close = true;
        }
        if go {
            app.sign_out();
            close = true;
        }
        if close {
            app.ui.confirm_signout = false;
        }
    }
}

fn toasts(app: &mut PocketApp, ui: &mut Ui) {
    if app.toasts.is_empty() {
        return;
    }
    let ctx = ui.ctx().clone();
    let p = palette(&ctx);
    let screen = ctx.content_rect();
    let max_w = (screen.width() - 24.0).min(420.0);
    let mut y = screen.bottom() - 16.0;
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::unique("toasts"),
    ));
    for t in app.toasts.iter().rev() {
        let galley = painter.layout(t.text.clone(), font(FS_SMALL + 1.0), p.text, max_w - 40.0);
        let size = galley.size() + vec2(40.0, 18.0);
        let rect = Rect::from_min_size(
            egui::pos2(screen.center().x - size.x / 2.0, y - size.y),
            size,
        );
        painter.rect_filled(
            rect.translate(vec2(0.0, 2.0)),
            CornerRadius::same(8),
            Color32::from_black_alpha(40),
        );
        painter.rect_filled(rect, CornerRadius::same(8), p.surface);
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            egui::Stroke::new(1.0, p.border),
            egui::StrokeKind::Inside,
        );
        let (icon, c) = match t.kind {
            ToastKind::Info => (ph::INFO, p.accent),
            ToastKind::Error => (ph::WARNING_CIRCLE, p.danger),
        };
        painter.text(
            egui::pos2(rect.left() + 16.0, rect.center().y),
            Align2::CENTER_CENTER,
            icon,
            crate::theme::icon_font(16.0),
            c,
        );
        painter.galley(
            egui::pos2(rect.left() + 30.0, rect.top() + 9.0),
            galley,
            p.text,
        );
        y = rect.top() - 8.0;
    }
}

/// Small rounded "chip" used for time controls and filters. Returns clicked.
pub fn chip(ui: &mut Ui, text: &str, selected: bool) -> bool {
    let p = palette(ui.ctx());
    let f = if selected {
        font_bold(FS_SMALL + 1.0)
    } else {
        font(FS_SMALL + 1.0)
    };
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), f.clone(), p.text);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 20.0, 30.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, text));
    let (bg, fg) = if selected {
        (p.accent, p.on_accent)
    } else if resp.hovered() {
        (p.border, p.text)
    } else {
        (p.surface_alt, p.text)
    };
    ui.painter().rect_filled(r, CornerRadius::same(15), bg);
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, text, f, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
