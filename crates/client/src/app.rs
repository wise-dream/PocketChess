//! Application controller: owns the state, talks to the network worker, reacts to events.

use crate::i18n::{T, fmt, tr};
use crate::net::{ConnState, Net, NetCmd, NetEvent};
use crate::settings::{HotkeyAction, Settings, ThemePref, ViewMode, normalize_server_url};
use crate::sound::Sfx;
use crate::store::{Anim, GameView, PendingMove, Store};
use chess_core::{Color, EndReason, GameResult, PgnHeaders};
use protocol::*;
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub enum Screen {
    Onboarding,
    Home,
    Rooms,
    CreateRoom,
    Games,
    Game(GameId),
    Friends,
    History,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TcChoice {
    None,
    Preset(u64, u64),
    Custom,
}

pub const TC_PRESETS: [(u64, u64); 7] =
    [(3, 0), (3, 2), (5, 0), (5, 3), (10, 0), (10, 5), (15, 10)];

pub struct CreateForm {
    pub visibility: Visibility,
    pub color: ColorPref,
    pub tc: TcChoice,
    pub custom_min: f32,
    pub custom_inc: f32,
    /// When set, the form invites this friend instead of creating an open room.
    pub invite: Option<UserInfo>,
}

impl Default for CreateForm {
    fn default() -> Self {
        CreateForm {
            visibility: Visibility::Private,
            color: ColorPref::Random,
            tc: TcChoice::None,
            custom_min: 20.0,
            custom_inc: 10.0,
            invite: None,
        }
    }
}

impl CreateForm {
    pub fn time(&self) -> Option<TimeControl> {
        match self.tc {
            TcChoice::None => None,
            TcChoice::Preset(m, i) => Some(TimeControl::minutes(m, i)),
            TcChoice::Custom => Some(TimeControl {
                initial_ms: (self.custom_min.clamp(0.5, 180.0) * 60_000.0) as u64,
                increment_ms: (self.custom_inc.clamp(0.0, 180.0) as u64) * 1000,
            }),
        }
    }
}

#[derive(Default)]
pub struct Onboarding {
    pub name: String,
    pub server: String,
    pub key: String,
    pub restore: bool,
    pub error: Option<String>,
}

pub struct UiState {
    pub screen: Screen,
    pub back_stack: Vec<Screen>,
    pub join_code: String,
    pub create: CreateForm,
    pub onboarding: Onboarding,
    pub friend_code: String,
    pub name_edit: String,
    pub server_edit: String,
    pub show_key: bool,
    pub confirm_resign: Option<GameId>,
    pub confirm_signout: bool,
    pub capture_hotkey: Option<HotkeyAction>,
    /// Last room I created (shown with its invite code after creation).
    pub created_room: Option<RoomId>,
    /// Premoves queued per game, played one per turn as soon as it is my move.
    pub premoves: HashMap<GameId, Vec<chess_core::UciMove>>,
    /// Phone: touches on the board draw marks and arrows instead of moving pieces.
    pub draw_mode: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Error,
}

pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub until: Instant,
}

#[derive(Debug, Clone)]
enum Purpose {
    /// Show errors as a toast.
    Toast,
    CreateRoom,
    Join,
    OpenGame(GameId),
    Move {
        game: GameId,
        cmd_id: String,
    },
    History {
        append: bool,
    },
    RotateKey,
    SetName,
    Invite(String),
    AddFriend,
    GameAction(GameId),
}

pub struct PocketApp {
    pub settings: Settings,
    pub store: Store,
    pub ui: UiState,
    pub conn: ConnState,
    net: Option<Net>,
    next_req: u64,
    requests: HashMap<u64, Purpose>,
    pub pieces: crate::pieces::PieceSet,
    pub thumbs: crate::pieces::PieceSet,
    sound: crate::sound::Player,
    pub tray: Option<crate::tray::Tray>,
    pub toasts: Vec<Toast>,
    pub focused: bool,
    pub hidden: bool,
    pub wayland: bool,
    last_title: String,
    lobby_watching: bool,
    settings_dirty: Option<Instant>,
    quitting: bool,
    theme_applied: Option<ThemePref>,
    applied_on_top: Option<bool>,
    pub tray_supported: bool,
}

impl PocketApp {
    /// Creates the app. `net` is None in UI tests that inject data directly.
    pub fn new(
        ctx: &egui::Context,
        settings: Settings,
        with_net: bool,
        wayland: bool,
    ) -> PocketApp {
        crate::theme::install_fonts(ctx);
        crate::theme::apply(ctx);
        let net = with_net.then(|| {
            let c = ctx.clone();
            Net::new(move || c.request_repaint())
        });
        let has_profile = settings.account_key.is_some() || !settings.name.is_empty();
        let ui = UiState {
            screen: if has_profile {
                Screen::Home
            } else {
                Screen::Onboarding
            },
            back_stack: Vec::new(),
            join_code: String::new(),
            create: CreateForm::default(),
            onboarding: Onboarding {
                name: settings.name.clone(),
                server: display_server(&settings.server_url),
                ..Default::default()
            },
            friend_code: String::new(),
            name_edit: settings.name.clone(),
            server_edit: display_server(&settings.server_url),
            show_key: false,
            confirm_resign: None,
            confirm_signout: false,
            capture_hotkey: None,
            created_room: None,
            premoves: HashMap::new(),
            draw_mode: false,
        };
        let mut app = PocketApp {
            settings,
            store: Store::default(),
            ui,
            conn: ConnState::Idle,
            net,
            next_req: 1,
            requests: HashMap::new(),
            pieces: crate::pieces::PieceSet::new(),
            thumbs: crate::pieces::PieceSet::new(),
            sound: crate::sound::Player::new(),
            tray: None,
            toasts: Vec::new(),
            focused: true,
            hidden: false,
            wayland,
            last_title: String::new(),
            lobby_watching: false,
            settings_dirty: None,
            quitting: false,
            theme_applied: None,
            applied_on_top: None,
            tray_supported: false,
        };
        if has_profile {
            app.connect();
        }
        app
    }

    pub fn init_tray(&mut self, ctx: &egui::Context) {
        let l = self.settings.language;
        self.tray = crate::tray::Tray::new(ctx, tr(l, T::ShowWindow), tr(l, T::Quit));
        self.tray_supported = self.tray.is_some();
    }

    pub fn t(&self, t: T) -> &'static str {
        tr(self.settings.language, t)
    }

    pub fn mark_settings_dirty(&mut self) {
        self.settings_dirty = Some(Instant::now());
    }

    pub fn save_settings_now(&mut self) {
        self.settings.save();
        self.settings_dirty = None;
    }

    // ------------------------------------------------------------------ connection

    pub fn connect(&mut self) {
        if let Some(net) = &self.net {
            net.cmd(NetCmd::Connect {
                url: self.settings.server_url.clone(),
                key: self.settings.account_key.clone(),
                name: self.settings.name.clone(),
            });
        }
    }

    pub fn retry_now(&self) {
        if let Some(net) = &self.net {
            net.cmd(NetCmd::RetryNow);
        }
    }

    pub fn is_connected(&self) -> bool {
        self.conn == ConnState::Connected
    }

    fn send_req(&mut self, cmd: Command, purpose: Purpose) -> bool {
        let Some(net) = &self.net else { return false };
        if !self.is_connected() {
            return false;
        }
        let id = self.next_req;
        self.next_req += 1;
        self.requests.insert(id, purpose);
        net.send(ClientMsg::Req { id, cmd });
        true
    }

    /// Sends a request; tells the user if we are offline.
    fn request(&mut self, cmd: Command, purpose: Purpose) {
        if !self.send_req(cmd, purpose) {
            self.toast_error(self.t(T::NotConnected).to_string());
        }
    }

    pub fn complete_onboarding(&mut self) {
        let l = self.settings.language;
        let ob = &mut self.ui.onboarding;
        ob.error = None;
        let Some(url) = normalize_server_url(&ob.server) else {
            ob.error = Some(tr(l, T::InvalidServer).into());
            return;
        };
        if ob.restore {
            let key = normalize_code(&ob.key);
            if key.len() < 20 {
                ob.error = Some(tr(l, T::ProfileKeyHint).into());
                return;
            }
            self.settings.account_key = Some(key);
        } else {
            let Some(name) = clean_name(&ob.name) else {
                ob.error = Some(tr(l, T::InvalidName).into());
                return;
            };
            self.settings.name = name;
            self.settings.account_key = None;
        }
        self.settings.server_url = url;
        self.ui.server_edit = display_server(&self.settings.server_url);
        self.ui.name_edit = self.settings.name.clone();
        self.save_settings_now();
        self.store.clear_session();
        self.ui.back_stack.clear();
        self.ui.screen = Screen::Home;
        self.connect();
    }

    pub fn change_server(&mut self, input: &str) -> bool {
        let Some(url) = normalize_server_url(input) else {
            self.toast_error(self.t(T::InvalidServer).into());
            return false;
        };
        if url != self.settings.server_url {
            // A different server knows nothing about this profile.
            self.settings.server_url = url;
            self.store.clear_session();
            self.save_settings_now();
        }
        self.ui.server_edit = display_server(&self.settings.server_url);
        self.connect();
        true
    }

    pub fn sign_out(&mut self) {
        if let Some(net) = &self.net {
            net.cmd(NetCmd::Disconnect);
        }
        self.settings.account_key = None;
        self.settings.name.clear();
        self.save_settings_now();
        self.store.clear_session();
        self.ui.onboarding = Onboarding {
            server: display_server(&self.settings.server_url),
            ..Default::default()
        };
        self.ui.back_stack.clear();
        self.ui.screen = Screen::Onboarding;
    }

    // ------------------------------------------------------------------ navigation

    pub fn go(&mut self, s: Screen) {
        if self.ui.screen != s {
            let prev = std::mem::replace(&mut self.ui.screen, s);
            if prev != Screen::Onboarding {
                self.ui.back_stack.push(prev);
                if self.ui.back_stack.len() > 20 {
                    self.ui.back_stack.remove(0);
                }
            }
        }
    }

    /// Top-level navigation (sidebar): resets the back stack.
    pub fn nav(&mut self, s: Screen) {
        self.ui.back_stack.clear();
        self.ui.screen = s;
    }

    pub fn back(&mut self) {
        let s = self.ui.back_stack.pop().unwrap_or(Screen::Home);
        self.ui.screen = s;
    }

    pub fn open_game(&mut self, id: &str) {
        self.go(Screen::Game(id.to_string()));
        self.send_req(
            Command::GetGame {
                game_id: id.to_string(),
            },
            Purpose::OpenGame(id.to_string()),
        );
    }

    // ------------------------------------------------------------------ commands

    pub fn create_room(&mut self) {
        let f = &self.ui.create;
        let settings = RoomSettings {
            visibility: f.visibility,
            color: f.color,
            time: f.time(),
        };
        match f.invite.clone() {
            Some(friend) => self.request(
                Command::InviteFriend {
                    user_id: friend.id.clone(),
                    settings,
                },
                Purpose::Invite(friend.name),
            ),
            None => self.request(Command::CreateRoom { settings }, Purpose::CreateRoom),
        }
    }

    pub fn join_code(&mut self, code: &str) {
        let code = normalize_code(code_from_invite(code));
        if code.is_empty() {
            return;
        }
        self.request(Command::JoinByCode { code }, Purpose::Join);
    }

    pub fn join_room(&mut self, room_id: &str) {
        self.request(
            Command::JoinRoom {
                room_id: room_id.to_string(),
            },
            Purpose::Join,
        );
    }

    pub fn cancel_room(&mut self, room_id: &str) {
        self.request(
            Command::CancelRoom {
                room_id: room_id.to_string(),
            },
            Purpose::Toast,
        );
    }

    pub fn decline_invite(&mut self, room_id: &str) {
        self.request(
            Command::DeclineInvite {
                room_id: room_id.to_string(),
            },
            Purpose::Toast,
        );
    }

    pub fn game_cmd(&mut self, game: &str, cmd: Command) {
        self.request(cmd, Purpose::GameAction(game.to_string()));
    }

    pub fn load_history(&mut self, append: bool) {
        let before = if append {
            self.store.history.last().and_then(|g| g.ended_at)
        } else {
            None
        };
        if self.send_req(
            Command::History { before, limit: 30 },
            Purpose::History { append },
        ) && !append
        {
            self.store.history_loaded = true;
        }
    }

    pub fn add_friend(&mut self, code: &str) {
        let code = normalize_code(code);
        if !code.is_empty() {
            self.request(Command::AddFriend { code }, Purpose::AddFriend);
        }
    }

    pub fn add_friend_user(&mut self, user_id: &str) {
        self.request(
            Command::AddFriendUser {
                user_id: user_id.to_string(),
            },
            Purpose::AddFriend,
        );
    }

    pub fn friend_cmd(&mut self, cmd: Command) {
        self.request(cmd, Purpose::Toast);
    }

    pub fn set_name(&mut self, name: &str) {
        match clean_name(name) {
            Some(n) => self.request(Command::SetName { name: n }, Purpose::SetName),
            None => self.toast_error(self.t(T::InvalidName).into()),
        }
    }

    pub fn rotate_key(&mut self) {
        self.request(Command::RotateKey, Purpose::RotateKey);
    }

    /// Plays a move from the board.
    /// Plays the first queued premove of every game where it is now my move. An illegal
    /// premove (the opponent's move changed the position) drops the whole queue.
    pub fn run_premoves(&mut self, ctx: &egui::Context) {
        if self.ui.premoves.is_empty() {
            return;
        }
        let me = self.store.me_id().to_string();
        let now = ctx.input(|i| i.time);
        let ids: Vec<GameId> = self.ui.premoves.keys().cloned().collect();
        for id in ids {
            let Some(gv) = self.store.games.get(&id) else {
                self.ui.premoves.remove(&id);
                continue;
            };
            if !gv.is_active() || !self.settings.premoves {
                self.ui.premoves.remove(&id);
                continue;
            }
            if !gv.my_turn(&me) {
                continue;
            }
            let Some(queue) = self.ui.premoves.get_mut(&id) else {
                continue;
            };
            let mut mv = queue.remove(0);
            if queue.is_empty() {
                self.ui.premoves.remove(&id);
            }
            if !gv.display.legal_targets(mv.from).contains(&mv.to) {
                self.ui.premoves.remove(&id);
                continue;
            }
            mv.promotion = gv
                .display
                .is_promotion(mv.from, mv.to)
                .then(|| mv.promotion.unwrap_or(chess_core::PieceKind::Queen));
            self.play_move(&id, mv, false, now);
        }
    }

    pub fn play_move(&mut self, game_id: &str, mv: chess_core::UciMove, dragged: bool, now: f64) {
        let me = self.store.me_id().to_string();
        let anims = self.settings.animations;
        let Some(gv) = self.store.games.get_mut(game_id) else {
            return;
        };
        if !gv.my_turn(&me) {
            return;
        }
        let uci = mv.to_string();
        let ply = gv.game.ply();
        let cmd_id = uuid::Uuid::new_v4().simple().to_string();
        gv.pending = Some(PendingMove {
            uci: uci.clone(),
            cmd_id: cmd_id.clone(),
            ply,
        });
        gv.view_ply = None;
        gv.rebuild_display();
        let Some(played) = gv.display.moves().last().cloned() else {
            return;
        };
        gv.anim = (!dragged && anims).then_some(Anim {
            from: played.from,
            to: played.to,
            ply: ply + 1,
            start: now,
        });
        let sfx = if played.check {
            Sfx::Check
        } else if played.capture {
            Sfx::Capture
        } else {
            Sfx::Move
        };
        self.play(sfx);
        let cmd = Command::Move {
            game_id: game_id.to_string(),
            ply: ply as u32,
            uci,
            cmd_id: cmd_id.clone(),
        };
        // Offline: the pending move stays and is re-sent after reconnecting.
        self.send_req(
            cmd,
            Purpose::Move {
                game: game_id.to_string(),
                cmd_id,
            },
        );
    }

    // ------------------------------------------------------------------ feedback

    pub fn toast(&mut self, text: String) {
        self.toasts.push(Toast {
            text,
            kind: ToastKind::Info,
            until: Instant::now() + Duration::from_secs(3),
        });
        if self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
    }

    pub fn toast_error(&mut self, text: String) {
        self.toasts.push(Toast {
            text,
            kind: ToastKind::Error,
            until: Instant::now() + Duration::from_secs(5),
        });
        if self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
    }

    pub fn play(&mut self, sfx: Sfx) {
        if self.settings.sound && !self.settings.do_not_disturb {
            self.sound.play(sfx, self.settings.volume);
        }
    }

    /// The user is not looking at the app: use system notifications.
    fn away(&self) -> bool {
        !self.focused || self.hidden
    }

    fn notify(&mut self, ctx: &egui::Context, body: String, important: bool) {
        if self.settings.do_not_disturb {
            return;
        }
        if self.away() {
            if self.settings.notifications {
                crate::notify::show("Pocket Chess", &body);
            }
            self.play(Sfx::Notify);
            if important && self.settings.flash_taskbar {
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Informational,
                ));
            }
        } else {
            self.toast(body);
        }
    }

    pub fn copy(&mut self, ctx: &egui::Context, text: String) {
        crate::clipboard::set(ctx, text);
        self.toast(self.t(T::Copied).into());
    }

    pub fn invite_text(&self, code: &str) -> String {
        fmt(
            self.t(T::InviteText),
            &[
                &display_server(&self.settings.server_url),
                &format_code(code),
            ],
        )
    }

    // ------------------------------------------------------------------ PGN

    pub fn pgn(&self, gv: &GameView) -> String {
        let s = &gv.state;
        let headers = PgnHeaders {
            event: "Pocket Chess casual game".into(),
            site: display_server(&self.settings.server_url),
            date: crate::ui::widgets::format_date_pgn(s.created_at),
            white: s.white.name.clone(),
            black: s.black.name.clone(),
            time_control: Some(s.time.map(|t| t.pgn()).unwrap_or_else(|| "-".into())),
            termination: s.reason.map(|r| match r {
                EndReason::Timeout | EndReason::TimeoutInsufficientMaterial => {
                    "time forfeit".into()
                }
                EndReason::Aborted => "abandoned".into(),
                _ => "normal".into(),
            }),
        };
        gv.game.pgn(&headers, s.result)
    }

    pub fn save_pgn(&mut self, game_id: &str) {
        let Some(gv) = self.store.games.get(game_id) else {
            return;
        };
        let text = self.pgn(gv);
        let dir = directories::UserDirs::new()
            .and_then(|u| {
                u.download_dir()
                    .map(|d| d.to_path_buf())
                    .or_else(|| Some(u.home_dir().to_path_buf()))
            })
            .unwrap_or_else(std::env::temp_dir);
        let safe = |s: &str| {
            s.chars()
                .map(|c| if c.is_alphanumeric() { c } else { '_' })
                .collect::<String>()
        };
        let name = format!(
            "pocket-chess_{}_{}-vs-{}_{}.pgn",
            crate::ui::widgets::format_date_pgn(gv.state.created_at).replace('.', "-"),
            safe(&gv.state.white.name),
            safe(&gv.state.black.name),
            &gv.state.id[gv.state.id.len().saturating_sub(6)..]
        );
        let path = dir.join(name);
        match std::fs::write(&path, text) {
            Ok(_) => self.toast(fmt(self.t(T::Saved), &[&path.display().to_string()])),
            Err(e) => self.toast_error(e.to_string()),
        }
    }

    pub fn result_text(&self, gv: &GameView) -> String {
        let me = self.store.me_id();
        let (Some(result), Some(reason)) = (gv.state.result, gv.state.reason) else {
            return String::new();
        };
        let head = match (result.winner(), gv.my_color(me)) {
            (None, _) => self.t(T::ResultDraw),
            (Some(w), Some(c)) if w == c => self.t(T::YouWon),
            (Some(_), Some(_)) => self.t(T::YouLost),
            (Some(Color::White), None) => self.t(T::ResultWhiteWins),
            (Some(Color::Black), None) => self.t(T::ResultBlackWins),
        };
        format!("{head} · {}", self.reason_text(reason))
    }

    pub fn reason_text(&self, r: EndReason) -> &'static str {
        self.t(match r {
            EndReason::Checkmate => T::ReasonCheckmate,
            EndReason::Resignation => T::ReasonResignation,
            EndReason::Timeout => T::ReasonTimeout,
            EndReason::Stalemate => T::ReasonStalemate,
            EndReason::Agreement => T::ReasonAgreement,
            EndReason::ThreefoldRepetition => T::ReasonThreefold,
            EndReason::FivefoldRepetition => T::ReasonFivefold,
            EndReason::FiftyMoves => T::ReasonFifty,
            EndReason::SeventyFiveMoves => T::ReasonSeventyFive,
            EndReason::DeadPosition => T::ReasonDead,
            EndReason::TimeoutInsufficientMaterial => T::ReasonTimeoutDraw,
            EndReason::Aborted => T::ReasonAborted,
        })
    }

    fn error_text(&self, code: ErrorCode, message: &str) -> String {
        let base = match code {
            ErrorCode::NotFound => self.t(T::ErrNotFound),
            ErrorCode::Forbidden => self.t(T::ErrForbidden),
            ErrorCode::Conflict => return message.to_string(),
            ErrorCode::RateLimited => self.t(T::ErrRateLimited),
            ErrorCode::Internal => self.t(T::ErrInternal),
            ErrorCode::IllegalMove => self.t(T::IllegalMove),
            _ => return format!("{}: {message}", self.t(T::ErrOther)),
        };
        base.to_string()
    }

    // ------------------------------------------------------------------ window

    pub fn set_view_mode(&mut self, ctx: &egui::Context, mode: ViewMode) {
        // A phone app fills the screen; the layout adapts to it on its own.
        if mode == self.settings.view_mode || crate::MOBILE {
            return;
        }
        if let Some(r) = ctx.input(|i| i.viewport().inner_rect) {
            self.settings
                .sizes
                .set(self.settings.view_mode, [r.width(), r.height()]);
        }
        self.settings.view_mode = mode;
        let s = self.settings.sizes.get(mode);
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(s[0], s[1])));
        self.mark_settings_dirty();
    }

    /// Wayland gives clients no way to keep a window above others (winit ignores the request).
    pub fn can_pin(&self) -> bool {
        !self.wayland && !crate::MOBILE
    }

    pub fn toggle_on_top(&mut self) {
        if !self.can_pin() {
            self.toast_error(self.t(T::OnTopUnsupported).into());
            return;
        }
        self.settings.always_on_top = !self.settings.always_on_top;
        self.mark_settings_dirty();
    }

    pub fn flip(&mut self, game: &str) {
        self.settings.toggle_flip(game);
        self.mark_settings_dirty();
    }

    /// Whether this window system supports hiding the window (needed for "close to tray").
    pub fn can_hide(&self) -> bool {
        !self.wayland && !crate::MOBILE
    }

    fn show_window(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        // Explicit user action from the tray: bringing the window forward is expected.
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    // ------------------------------------------------------------------ per-frame logic

    pub fn logic(&mut self, ctx: &egui::Context) {
        // Shared widgets read the UI language from egui memory.
        ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("lang"), self.settings.language));
        // Theme and window level follow settings.
        if self.theme_applied != Some(self.settings.theme) {
            ctx.set_theme(match self.settings.theme {
                ThemePref::System => egui::ThemePreference::System,
                ThemePref::Light => egui::ThemePreference::Light,
                ThemePref::Dark => egui::ThemePreference::Dark,
            });
            self.theme_applied = Some(self.settings.theme);
        }
        if self.applied_on_top != Some(self.settings.always_on_top) {
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                if self.settings.always_on_top {
                    egui::WindowLevel::AlwaysOnTop
                } else {
                    egui::WindowLevel::Normal
                },
            ));
            self.applied_on_top = Some(self.settings.always_on_top);
        }

        let (focused, minimized, close) = ctx.input(|i| {
            let v = i.viewport();
            (
                v.focused.unwrap_or(true),
                v.minimized.unwrap_or(false),
                v.close_requested(),
            )
        });
        self.focused = focused && !minimized;
        if close
            && !self.quitting
            && self.settings.close_to_tray
            && self.tray.is_some()
            && self.can_hide()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.hidden = true;
        }
        if close {
            self.save_settings_now();
        }

        let events = self.net.as_ref().map(|n| n.poll()).unwrap_or_default();
        for e in events {
            self.on_net(ctx, e);
        }
        self.run_premoves(ctx);
        let tray_actions = self.tray.as_ref().map(|t| t.poll()).unwrap_or_default();
        for a in tray_actions {
            match a {
                crate::tray::TrayAction::Show => self.show_window(ctx),
                crate::tray::TrayAction::Quit => {
                    self.quitting = true;
                    self.save_settings_now();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }

        // Lobby subscription only while the rooms screen is visible.
        let want_lobby = self.ui.screen == Screen::Rooms && self.is_connected() && !self.hidden;
        if want_lobby != self.lobby_watching
            && self.send_req(Command::WatchLobby { on: want_lobby }, Purpose::Toast)
        {
            self.lobby_watching = want_lobby;
        }
        if !self.is_connected() {
            self.lobby_watching = false;
        }
        if self.ui.screen == Screen::History && !self.store.history_loaded && self.is_connected() {
            self.load_history(false);
        }

        // Title shows how many games wait for my move.
        let me = self.store.me_id().to_string();
        let waiting = self
            .store
            .active
            .iter()
            .filter(|g| g.color_of_summary(&me) == Some(g.side_to_move()))
            .count();
        let title = if waiting > 0 {
            format!("({waiting}) Pocket Chess")
        } else {
            "Pocket Chess".to_string()
        };
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }

        // Timers: clocks, toasts, retry countdown, debounced settings save.
        let now = Instant::now();
        self.toasts.retain(|t| t.until > now);
        let mut next: Option<Duration> = self.toasts.iter().map(|t| t.until - now).min();
        let mut wake = |d: Duration| next = Some(next.map_or(d, |n| n.min(d)));
        if let Screen::Game(id) = &self.ui.screen
            && let Some(gv) = self.store.games.get(id)
            && let Some(c) = gv.state.clock.and_then(|c| c.running)
            && let Some(ms) = gv.remaining_ms(c)
        {
            let step = if ms < 10_000 {
                100
            } else {
                (ms % 1000).max(20)
            };
            wake(Duration::from_millis(step));
        }
        if let ConnState::Waiting { retry_at, .. } = &self.conn {
            wake(
                retry_at
                    .saturating_duration_since(now)
                    .min(Duration::from_secs(1)),
            );
        }
        if let Some(t) = self.settings_dirty {
            let due = t + Duration::from_millis(800);
            if now >= due {
                self.save_settings_now();
            } else {
                wake(due - now);
            }
        }
        if let Some(d) = next {
            ctx.request_repaint_after(d);
        }
        if let Some(tray) = &self.tray {
            let l = self.settings.language;
            tray.set_labels(tr(l, T::ShowWindow), tr(l, T::Quit));
        }
    }

    pub fn handle_hotkeys(&mut self, ctx: &egui::Context) {
        if self.ui.capture_hotkey.is_some() || self.ui.screen == Screen::Onboarding {
            return;
        }
        let typing = ctx.memory(|m| m.focused().is_some());
        let pressed: Vec<(egui::Key, egui::Modifiers)> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        repeat,
                        ..
                    } if !*repeat
                        || matches!(key, egui::Key::ArrowLeft | egui::Key::ArrowRight) =>
                    {
                        Some((*key, *modifiers))
                    }
                    _ => None,
                })
                .collect()
        });
        for (key, m) in pressed {
            let action = self.settings.hotkeys.iter().find_map(|(a, b)| {
                (egui::Key::from_name(&b.key) == Some(key)
                    && b.ctrl == m.command
                    && b.shift == m.shift
                    && b.alt == m.alt)
                    .then_some(*a)
            });
            let Some(action) = action else { continue };
            let plain = !m.command && !m.alt;
            if typing && plain {
                continue;
            }
            self.run_action(ctx, action);
        }
    }

    pub fn run_action(&mut self, ctx: &egui::Context, action: HotkeyAction) {
        let game = if let Screen::Game(id) = &self.ui.screen {
            Some(id.clone())
        } else {
            None
        };
        match action {
            HotkeyAction::ModeFull => self.set_view_mode(ctx, ViewMode::Full),
            HotkeyAction::ModeCompact => self.set_view_mode(ctx, ViewMode::Compact),
            HotkeyAction::ModeMini => self.set_view_mode(ctx, ViewMode::Mini),
            HotkeyAction::CycleMode => {
                let m = self.settings.view_mode.next();
                self.set_view_mode(ctx, m)
            }
            HotkeyAction::AlwaysOnTop => self.toggle_on_top(),
            HotkeyAction::FlipBoard => {
                if let Some(g) = game {
                    self.flip(&g);
                }
            }
            HotkeyAction::Back => {
                if self.ui.confirm_resign.is_some() || self.ui.confirm_signout {
                    self.ui.confirm_resign = None;
                    self.ui.confirm_signout = false;
                } else if self.ui.screen != Screen::Home {
                    self.back();
                }
            }
            HotkeyAction::PrevMove
            | HotkeyAction::NextMove
            | HotkeyAction::FirstMove
            | HotkeyAction::LastMove => {
                if let Some(g) = game
                    && let Some(gv) = self.store.games.get_mut(&g)
                {
                    let last = gv.display.ply();
                    let cur = gv.shown_ply();
                    let new = match action {
                        HotkeyAction::PrevMove => cur.saturating_sub(1),
                        HotkeyAction::NextMove => (cur + 1).min(last),
                        HotkeyAction::FirstMove => 0,
                        _ => last,
                    };
                    gv.view_ply = if new >= last { None } else { Some(new) };
                    gv.anim = None;
                }
            }
        }
    }

    // ------------------------------------------------------------------ network events

    fn on_net(&mut self, ctx: &egui::Context, e: NetEvent) {
        match e {
            NetEvent::State(s) => {
                if s != ConnState::Connected {
                    // Responses to in-flight requests will never arrive.
                    self.requests.clear();
                }
                self.conn = s;
            }
            NetEvent::Welcome { me, new_key } => {
                if self.store.me.as_ref().is_some_and(|m| m.id != me.id) {
                    self.store.clear_session();
                }
                if let Some(k) = new_key {
                    self.settings.account_key = Some(k);
                }
                self.settings.name = me.name.clone();
                if self.ui.name_edit.is_empty() {
                    self.ui.name_edit = me.name.clone();
                }
                self.save_settings_now();
                self.store.me = Some(me);
                self.ui.onboarding.error = None;
                // Re-send unconfirmed moves (idempotent thanks to cmd_id).
                let pending: Vec<(String, PendingMove)> = self
                    .store
                    .games
                    .iter()
                    .filter_map(|(id, g)| g.pending.clone().map(|p| (id.clone(), p)))
                    .collect();
                for (gid, p) in pending {
                    let cmd = Command::Move {
                        game_id: gid.clone(),
                        ply: p.ply as u32,
                        uci: p.uci.clone(),
                        cmd_id: p.cmd_id.clone(),
                    };
                    self.send_req(
                        cmd,
                        Purpose::Move {
                            game: gid,
                            cmd_id: p.cmd_id,
                        },
                    );
                }
                if let Screen::Game(id) = self.ui.screen.clone() {
                    self.send_req(
                        Command::GetGame {
                            game_id: id.clone(),
                        },
                        Purpose::OpenGame(id),
                    );
                }
                self.store.history_loaded = false;
                self.lobby_watching = false;
            }
            NetEvent::Fatal { code, message } => {
                tracing::warn!("server refused session: {code:?} {message}");
                let text = match code {
                    ErrorCode::Unauthorized => self.t(T::KeyRejected).to_string(),
                    ErrorCode::UnsupportedProtocol => self.t(T::ProtocolMismatch).to_string(),
                    _ => message,
                };
                if code == ErrorCode::Unauthorized || code == ErrorCode::BadRequest {
                    self.ui.onboarding.error = Some(text);
                    self.ui.onboarding.server = display_server(&self.settings.server_url);
                    self.ui.onboarding.restore = self.settings.account_key.is_some();
                    self.ui.onboarding.key = self.settings.account_key.clone().unwrap_or_default();
                    self.ui.screen = Screen::Onboarding;
                } else {
                    self.toast_error(text);
                }
            }
            NetEvent::Msg(ServerMsg::Resp { id, result }) => {
                if let Some(p) = self.requests.remove(&id) {
                    self.on_response(ctx, p, result);
                }
            }
            NetEvent::Msg(ServerMsg::Event { event }) => self.on_event(ctx, event),
            NetEvent::Msg(_) => {}
        }
    }

    fn on_response(&mut self, ctx: &egui::Context, p: Purpose, r: Response) {
        let data = match r {
            Response::Ok { data } => data,
            Response::Err { code, message } => {
                match &p {
                    Purpose::Move { game, cmd_id } => {
                        if let Some(gv) = self.store.games.get_mut(game)
                            && gv.pending.as_ref().is_some_and(|pm| &pm.cmd_id == cmd_id)
                        {
                            gv.pending = None;
                            gv.anim = None;
                            gv.rebuild_display();
                        }
                        let text =
                            fmt(self.t(T::MoveRejected), &[&self.error_text(code, &message)]);
                        self.toast_error(text);
                        let g = game.clone();
                        self.send_req(
                            Command::GetGame { game_id: g.clone() },
                            Purpose::OpenGame(g),
                        );
                    }
                    Purpose::OpenGame(gid) if code == ErrorCode::NotFound => {
                        self.toast_error(self.t(T::GameNotFound).into());
                        if self.ui.screen == Screen::Game(gid.clone()) {
                            self.back();
                        }
                    }
                    Purpose::History { .. } => self.store.history_loaded = false,
                    _ => {
                        let text = self.error_text(code, &message);
                        self.toast_error(text);
                    }
                }
                return;
            }
        };
        match (p, data) {
            (Purpose::GameAction(g), Some(Reply::Game { game })) if game.id != g => {
                // Accepted rematch: the reply is the new game.
                let id = game.id.clone();
                self.ingest_game(ctx, game, false);
                if self.ui.screen == Screen::Game(g) {
                    self.ui.screen = Screen::Game(id);
                }
            }
            (
                Purpose::OpenGame(_) | Purpose::Move { .. } | Purpose::GameAction(_),
                Some(Reply::Game { game }),
            ) => {
                self.ingest_game(ctx, game, false);
            }
            (Purpose::Join, Some(Reply::Game { game })) => {
                let id = game.id.clone();
                self.ui.join_code.clear();
                self.ingest_game(ctx, game, false);
                self.go(Screen::Game(id));
            }
            (Purpose::CreateRoom, Some(Reply::Room { room })) => {
                self.ui.created_room = Some(room.id.clone());
                if let Some(code) = &room.code
                    && room.settings.visibility == Visibility::Private
                {
                    let text = self.invite_text(code);
                    self.copy(ctx, text);
                }
                if !self.store.my_rooms.iter().any(|r| r.id == room.id) {
                    self.store.my_rooms.insert(0, room);
                }
                self.ui.back_stack.clear();
                self.ui.screen = Screen::Rooms;
            }
            (Purpose::Invite(name), Some(Reply::Room { .. })) => {
                self.toast(fmt(self.t(T::InviteSent), &[&name]));
                self.ui.create.invite = None;
                self.back();
            }
            (Purpose::History { append }, Some(Reply::History { games })) => {
                self.store.history_more = games.len() >= 30;
                if append {
                    self.store.history.extend(games);
                } else {
                    self.store.history = games;
                }
                self.store.history_loaded = true;
            }
            (Purpose::RotateKey, Some(Reply::Key { key })) => {
                self.settings.account_key = Some(key);
                self.save_settings_now();
                self.ui.show_key = true;
                self.toast(self.t(T::KeyRotated).into());
            }
            (Purpose::SetName, Some(Reply::Me { me })) => {
                self.settings.name = me.name.clone();
                self.ui.name_edit = me.name.clone();
                self.store.me = Some(me);
                self.save_settings_now();
                self.toast(
                    self.t(T::Saved)
                        .replace("{0}", "")
                        .trim_end_matches([':', ' '])
                        .to_string(),
                );
            }
            (Purpose::AddFriend, _) => {
                self.ui.friend_code.clear();
                self.toast(self.t(T::RequestSent).into());
            }
            _ => {}
        }
    }

    fn on_event(&mut self, ctx: &egui::Context, e: Event) {
        let me = self.store.me_id().to_string();
        match e {
            Event::Lobby { rooms } => {
                self.store.lobby = rooms;
                self.store.lobby_loaded = true;
            }
            Event::MyRooms { rooms } => self.store.my_rooms = rooms,
            Event::ActiveGames { games } => {
                self.store.active = games;
                self.store.active_loaded = true;
            }
            Event::Game { game } => self.ingest_game(ctx, game, true),
            Event::RoomJoined {
                game_id, opponent, ..
            } => {
                self.notify(ctx, fmt(self.t(T::NotifJoined), &[&opponent.name]), true);
                let on_lobby_screens = matches!(
                    self.ui.screen,
                    Screen::Home | Screen::Rooms | Screen::CreateRoom
                );
                if !self.away() && on_lobby_screens {
                    self.open_game(&game_id);
                }
                self.store.history_loaded = false;
            }
            Event::Invited { room } => {
                self.notify(
                    ctx,
                    fmt(self.t(T::NotifInvite), &[&room.creator.name]),
                    true,
                );
                if !self.store.my_rooms.iter().any(|r| r.id == room.id) {
                    self.store.my_rooms.insert(0, room);
                }
            }
            Event::InviteDeclined { by, .. } => {
                self.notify(ctx, fmt(self.t(T::NotifInviteDeclined), &[&by.name]), false)
            }
            Event::Presence { user_id, online } => self.store.set_presence(&user_id, online),
            Event::Friends { data } => self.store.friends = data,
            Event::FriendRequest { from } => {
                if from.id != me {
                    self.notify(
                        ctx,
                        fmt(self.t(T::NotifFriendRequest), &[&from.name]),
                        false,
                    );
                }
            }
        }
    }

    /// Merges a game snapshot and produces sounds/notifications for what changed.
    fn ingest_game(&mut self, ctx: &egui::Context, game: GameState, from_event: bool) {
        let me = self.store.me_id().to_string();
        let id = game.id.clone();
        let is_open = self.ui.screen == Screen::Game(id.clone());
        let now = ctx.input(|i| i.time);
        let my_color = game.color_of(&me);
        let opp_name = my_color
            .map(|c| game.player(c.opposite()).name.clone())
            .unwrap_or_default();

        let (added, old_status, old_draw, old_rematch) = match self.store.games.get_mut(&id) {
            Some(gv) => {
                let old = (gv.state.status, gv.state.draw_offer, gv.state.rematch_offer);
                match gv.apply(game) {
                    Some(added) => (added, old.0, old.1, old.2),
                    None => return,
                }
            }
            None => {
                // Not loaded before: use the summary to detect a new opponent move.
                let prev_ply = self
                    .store
                    .active
                    .iter()
                    .find(|s| s.id == id)
                    .map(|s| s.ply as usize);
                let status = game.status;
                let Some(gv) = GameView::new(game) else {
                    return;
                };
                let added = match prev_ply {
                    Some(p) if from_event && gv.game.ply() > p => gv.game.moves()[p..].to_vec(),
                    _ => Vec::new(),
                };
                let fresh = !from_event || prev_ply.is_none();
                self.store.games.insert(id.clone(), gv);
                if fresh {
                    return;
                }
                let _ = status;
                (added, GameStatus::Active, None, None)
            }
        };
        let Some(gv) = self.store.games.get_mut(&id) else {
            return;
        };
        // Keep the summary list consistent until the server pushes a new one.
        if let Some(s) = self.store.active.iter_mut().find(|s| s.id == id) {
            s.ply = gv.game.ply() as u32;
            s.fen = gv.game.fen();
        }
        let Some(my_color) = my_color else { return };
        let opp_color = my_color.opposite();

        // Opponent's new move.
        if let Some(last) = added.last()
            && gv.game.ply() % 2 == (if my_color == Color::White { 0 } else { 1 })
        {
            let ply = gv.game.ply();
            if is_open && self.settings.animations && added.len() == 1 && gv.view_ply.is_none() {
                gv.anim = Some(Anim {
                    from: last.from,
                    to: last.to,
                    ply,
                    start: now,
                });
            }
            let sfx = if last.check {
                Sfx::Check
            } else if last.capture {
                Sfx::Capture
            } else {
                Sfx::Move
            };
            let san = last.san.clone();
            let active = gv.is_active();
            if is_open && !self.away() {
                self.play(sfx);
            } else if active {
                self.notify(ctx, fmt(self.t(T::NotifYourMove), &[&opp_name, &san]), true);
            }
        }
        let Some(gv) = self.store.games.get(&id) else {
            return;
        };
        let st = gv.state.clone();
        if old_status == GameStatus::Active && st.status == GameStatus::Finished {
            let text = fmt(self.t(T::NotifGameOver), &[&self.result_text(gv)]);
            self.play(Sfx::GameEnd);
            if !is_open || self.away() {
                self.notify(ctx, text, true);
            }
            self.store.history_loaded = false;
        }
        if st.draw_offer == Some(opp_color) && old_draw != Some(opp_color) {
            self.notify(ctx, fmt(self.t(T::NotifDraw), &[&opp_name]), true);
        }
        if st.rematch_offer == Some(opp_color) && old_rematch != Some(opp_color) {
            self.notify(ctx, fmt(self.t(T::NotifRematch), &[&opp_name]), true);
        }
    }
}

/// Server URL as shown to people (no scheme, no default `/ws`).
pub fn display_server(url: &str) -> String {
    let s = url.trim_start_matches("wss://").trim_start_matches("ws://");
    s.strip_suffix("/ws").unwrap_or(s).to_string()
}

pub trait SummaryExt {
    fn color_of_summary(&self, me: &str) -> Option<Color>;
    fn opponent_of(&self, me: &str) -> &PlayerInfo;
    fn result_for(&self, me: &str) -> Option<i8>;
}

impl SummaryExt for GameSummary {
    fn color_of_summary(&self, me: &str) -> Option<Color> {
        if self.white.id == me {
            Some(Color::White)
        } else if self.black.id == me {
            Some(Color::Black)
        } else {
            None
        }
    }
    fn opponent_of(&self, me: &str) -> &PlayerInfo {
        if self.white.id == me {
            &self.black
        } else {
            &self.white
        }
    }
    /// 1 win, 0 draw, -1 loss.
    fn result_for(&self, me: &str) -> Option<i8> {
        let r = self.result?;
        Some(match (r, self.color_of_summary(me)) {
            (GameResult::Draw, _) => 0,
            (r, Some(c)) if r.winner() == Some(c) => 1,
            _ => -1,
        })
    }
}

/// Accepts a bare code or a whole pasted invite ("… Server: host · Code: ABCD-EFGH"):
/// the code is what follows the last colon.
pub fn code_from_invite(text: &str) -> &str {
    text.rsplit_once(':').map_or(text, |(_, code)| code).trim()
}

#[cfg(test)]
mod tests {
    use super::code_from_invite;

    #[test]
    fn invite_text_yields_code() {
        let en =
            "Play chess with me in Pocket Chess! Server: chess.example.com:7878 · Code: GZ5Q-XJ9W";
        let ru = "Сыграем в шахматы в Pocket Chess! Сервер: 10.0.2.2:7878 · Код: GZ5Q-XJ9W";
        assert_eq!(code_from_invite(en), "GZ5Q-XJ9W");
        assert_eq!(code_from_invite(ru), "GZ5Q-XJ9W");
        assert_eq!(code_from_invite(" gz5q-xj9w "), "gz5q-xj9w");
    }
}
