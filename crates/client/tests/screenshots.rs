//! Renders every screen at the reference window sizes, in both themes, to PNG files.
//!
//! Needs a GPU (or a software Vulkan/GL adapter), so it is ignored by default:
//!     cargo test -p pocket-chess --test screenshots -- --ignored --test-threads=1   # parallel wgpu devices crash some drivers
//! Output: $POCKET_SHOT_DIR (default target/screenshots).

use chess_core::Game;
use client::app::Screen;
use client::i18n::Lang;
use client::settings::{Settings, ThemePref, ViewMode};
use client::store::GameView;
use client::{PocketApp, net::ConnState};
use egui::vec2;
use egui_kittest::Harness;
use protocol::*;

fn player(id: &str, name: &str, online: bool) -> PlayerInfo {
    PlayerInfo {
        id: id.into(),
        name: name.into(),
        online,
    }
}

fn state(
    id: &str,
    moves: &[&str],
    white: PlayerInfo,
    black: PlayerInfo,
    time: Option<TimeControl>,
    version: u64,
) -> GameState {
    GameState {
        id: id.into(),
        white,
        black,
        time,
        moves: moves.iter().map(|s| s.to_string()).collect(),
        status: GameStatus::Active,
        result: None,
        reason: None,
        draw_offer: None,
        rematch_offer: None,
        rematch_game: None,
        clock: time.map(|t| ClockState {
            white_ms: t.initial_ms - 41_000,
            black_ms: t.initial_ms - 67_000,
            running: Some(Color::White),
        }),
        version,
        created_at: 1_765_200_000_000,
        updated_at: 1_765_280_000_000,
        ended_at: None,
    }
}

fn summary(g: &GameState) -> GameSummary {
    let game = Game::from_uci_moves(&g.moves).unwrap();
    GameSummary {
        id: g.id.clone(),
        white: g.white.clone(),
        black: g.black.clone(),
        time: g.time,
        ply: g.moves.len() as u32,
        status: g.status,
        result: g.result,
        reason: g.reason,
        last_move: g.moves.last().cloned(),
        fen: game.fen(),
        updated_at: g.updated_at,
        ended_at: g.ended_at,
    }
}

const ITALIAN: &[&str] = &[
    "e2e4", "e7e5", "g1f3", "b8c6", "f1c4", "f8c5", "c2c3", "g8f6", "d2d4", "e5d4", "c3d4", "c5b4",
    "b1c3", "f6e4", "e1g1", "e4c3", "b2c3", "b4c3", "d1b3", "d7d5", "c4d5", "e8g8",
];

pub fn demo_app(lang: Lang, theme: ThemePref, mode: ViewMode, screen: Screen) -> PocketApp {
    let ctx = egui::Context::default();
    let settings = Settings {
        name: "Anna".into(),
        language: lang,
        theme,
        view_mode: mode,
        account_key: Some("ABCDEFGHJKLMNPQRSTUVWXYZ23".into()),
        server_url: "wss://chess.example.org/ws".into(),
        ..Settings::default()
    };
    let mut app = PocketApp::new(&ctx, settings, false, false);
    app.conn = ConnState::Connected;
    let me = player("u_me", "Anna", true);
    app.store.me = Some(Me {
        id: me.id.clone(),
        name: me.name.clone(),
        friend_code: "K7QM4ZXA".into(),
    });
    let boris = player("u_b", "Boris", true);
    let vera = player("u_v", "Vera Ivanova", false);
    let greg = player("u_g", "Grigory", true);

    let g1 = state(
        "g_1",
        ITALIAN,
        me.clone(),
        boris.clone(),
        Some(TimeControl::minutes(5, 3)),
        30,
    );
    let mut g2 = state(
        "g_2",
        &["d2d4", "g8f6", "c2c4", "e7e6", "b1c3"],
        vera.clone(),
        me.clone(),
        None,
        9,
    );
    g2.draw_offer = None;
    let g3 = state("g_3", &["e2e4", "c7c5"], me.clone(), greg.clone(), None, 4);
    app.store.active = vec![summary(&g1), summary(&g3), summary(&g2)];
    app.store.active_loaded = true;
    for g in [g1, g2, g3] {
        app.store
            .games
            .insert(g.id.clone(), GameView::new(g).unwrap());
    }
    // Finished games
    let mut h1 = state(
        "g_h1",
        &["f2f3", "e7e5", "g2g4", "d8h4"],
        me.clone(),
        boris.clone(),
        Some(TimeControl::minutes(3, 2)),
        12,
    );
    h1.status = GameStatus::Finished;
    h1.result = Some(GameResult::BlackWins);
    h1.reason = Some(EndReason::Checkmate);
    h1.ended_at = Some(1_765_100_000_000);
    h1.clock = None;
    let mut h2 = state("g_h2", ITALIAN, vera.clone(), me.clone(), None, 40);
    h2.status = GameStatus::Finished;
    h2.result = Some(GameResult::Draw);
    h2.reason = Some(EndReason::Agreement);
    h2.ended_at = Some(1_765_000_000_000);
    let mut h3 = state(
        "g_h3",
        &["e2e4", "e7e5"],
        me.clone(),
        greg.clone(),
        Some(TimeControl::minutes(10, 0)),
        8,
    );
    h3.status = GameStatus::Finished;
    h3.result = Some(GameResult::WhiteWins);
    h3.reason = Some(EndReason::Resignation);
    h3.ended_at = Some(1_764_900_000_000);
    app.store.history = vec![summary(&h1), summary(&h2), summary(&h3)];
    app.store.history_loaded = true;
    app.store
        .games
        .insert(h1.id.clone(), GameView::new(h1).unwrap());

    let room = |id: &str, creator: &PlayerInfo, vis, color, time| RoomInfo {
        id: id.into(),
        code: None,
        creator: UserInfo {
            id: creator.id.clone(),
            name: creator.name.clone(),
        },
        settings: RoomSettings {
            visibility: vis,
            color,
            time,
        },
        invitee: None,
        created_at: 0,
    };
    app.store.lobby = vec![
        room(
            "r1",
            &greg,
            Visibility::Public,
            ColorPref::Random,
            Some(TimeControl::minutes(10, 0)),
        ),
        room(
            "r2",
            &player("u_d", "Dmitri", true),
            Visibility::Public,
            ColorPref::White,
            None,
        ),
        room(
            "r3",
            &player("u_e", "Elena Sokolova-Petrova", true),
            Visibility::Public,
            ColorPref::Black,
            Some(TimeControl::minutes(3, 2)),
        ),
    ];
    app.store.lobby_loaded = true;
    let mut mine = room(
        "r_mine",
        &me,
        Visibility::Private,
        ColorPref::Random,
        Some(TimeControl::minutes(15, 10)),
    );
    mine.code = Some("H4RZ7KQP".into());
    let mut invite = room("r_inv", &vera, Visibility::Private, ColorPref::White, None);
    invite.invitee = Some(UserInfo {
        id: me.id.clone(),
        name: me.name.clone(),
    });
    app.store.my_rooms = vec![mine, invite];
    app.store.friends = FriendsData {
        friends: vec![
            FriendInfo {
                user: UserInfo {
                    id: "u_b".into(),
                    name: "Boris".into(),
                },
                online: true,
                state: FriendState::Friend,
            },
            FriendInfo {
                user: UserInfo {
                    id: "u_v".into(),
                    name: "Vera Ivanova".into(),
                },
                online: false,
                state: FriendState::Friend,
            },
            FriendInfo {
                user: UserInfo {
                    id: "u_k".into(),
                    name: "Kirill".into(),
                },
                online: false,
                state: FriendState::Incoming,
            },
            FriendInfo {
                user: UserInfo {
                    id: "u_l".into(),
                    name: "Lena".into(),
                },
                online: false,
                state: FriendState::Outgoing,
            },
        ],
        recent: vec![UserInfo {
            id: "u_g".into(),
            name: "Grigory".into(),
        }],
    };
    app.ui.screen = screen;
    app
}

fn out_dir() -> std::path::PathBuf {
    let d = std::env::var("POCKET_SHOT_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/screenshots")
        });
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn shot(name: &str, size: (f32, f32), dark: bool, ppp: f32, app: PocketApp) {
    let theme = if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    let mut harness = Harness::builder()
        .with_size(vec2(size.0, size.1))
        .with_pixels_per_point(ppp)
        .with_theme(theme)
        .with_max_steps(8)
        .with_context_setup(|ctx| {
            client::theme::install_fonts(ctx);
            client::theme::apply(ctx);
        })
        .wgpu()
        .build_ui_state(|ui, app: &mut PocketApp| client::ui::root(app, ui), app);
    harness.run_ok();
    let img = harness.render().expect("render");
    let path = out_dir().join(format!(
        "{name}_{}x{}_{}{}.png",
        size.0 as u32,
        size.1 as u32,
        if dark { "dark" } else { "light" },
        if ppp != 1.0 { "_hidpi" } else { "" }
    ));
    img.save(&path).unwrap();
}

const SIZES: [(f32, f32); 6] = [
    (280.0, 340.0),
    (360.0, 440.0),
    (480.0, 600.0),
    (800.0, 600.0),
    (1280.0, 800.0),
    (1920.0, 1080.0),
];

#[test]
#[ignore = "needs a GPU adapter; run explicitly"]
fn screenshots_game_all_modes() {
    for &size in &SIZES {
        for dark in [false, true] {
            for (mode, tag) in [
                (ViewMode::Full, "full"),
                (ViewMode::Compact, "compact"),
                (ViewMode::Mini, "mini"),
            ] {
                let app = demo_app(
                    Lang::Ru,
                    ThemePref::System,
                    mode,
                    Screen::Game("g_1".into()),
                );
                shot(&format!("game_{tag}"), size, dark, 1.0, app);
            }
        }
    }
}

#[test]
#[ignore = "needs a GPU adapter; run explicitly"]
fn screenshots_screens() {
    let screens = [
        ("home", Screen::Home),
        ("rooms", Screen::Rooms),
        ("create", Screen::CreateRoom),
        ("games", Screen::Games),
        ("friends", Screen::Friends),
        ("history", Screen::History),
        ("settings", Screen::Settings),
        ("replay", Screen::Game("g_h1".into())),
        ("onboarding", Screen::Onboarding),
    ];
    for (name, screen) in screens {
        for &size in &SIZES {
            for dark in [false, true] {
                let lang = if dark { Lang::En } else { Lang::Ru };
                let app = demo_app(lang, ThemePref::System, ViewMode::Full, screen.clone());
                shot(name, size, dark, 1.0, app);
            }
        }
    }
}

#[test]
#[ignore = "needs a GPU adapter; run explicitly"]
fn screenshots_hidpi() {
    let app = demo_app(
        Lang::En,
        ThemePref::System,
        ViewMode::Full,
        Screen::Game("g_1".into()),
    );
    shot("game_full", (1280.0, 800.0), false, 2.0, app);
    let app = demo_app(
        Lang::En,
        ThemePref::System,
        ViewMode::Compact,
        Screen::Game("g_1".into()),
    );
    shot("game_compact", (360.0, 440.0), true, 2.0, app);
}

/// Board drawing and premoves: arrows (one bent knight arrow), coloured square marks and
/// two queued premoves while the opponent is to move.
#[test]
#[ignore = "needs a GPU adapter; run explicitly"]
fn screenshots_drawing_and_premoves() {
    use egui::{Event, Modifiers, PointerButton, Pos2};
    use egui_kittest::kittest::Queryable;
    for dark in [false, true] {
        let mut app = demo_app(
            Lang::Ru,
            ThemePref::System,
            ViewMode::Full,
            Screen::Game("g_1".into()),
        );
        // One more white move: now Boris (black) is to move and Anna can premove.
        let mut moves = ITALIAN.to_vec();
        moves.push("a1b1");
        let g = state(
            "g_1",
            &moves,
            player("u_me", "Anna", true),
            player("u_b", "Boris", true),
            Some(TimeControl::minutes(5, 3)),
            31,
        );
        app.store
            .games
            .insert("g_1".into(), GameView::new(g).unwrap());
        app.ui.premoves.insert(
            "g_1".into(),
            ["c1g5", "b3f7"]
                .iter()
                .map(|m| chess_core::UciMove::parse(m).unwrap())
                .collect(),
        );
        let size = (1280.0, 800.0);
        let mut h = Harness::builder()
            .with_size(vec2(size.0, size.1))
            .with_theme(if dark {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            })
            .with_max_steps(8)
            .with_context_setup(|ctx| {
                client::theme::install_fonts(ctx);
                client::theme::apply(ctx);
            })
            .wgpu()
            .build_ui_state(|ui, app: &mut PocketApp| client::ui::root(app, ui), app);
        h.run_ok();
        let rect = h.get_by_label("Chessboard").rect();
        let at = |sq: &str| -> Pos2 {
            let f = (sq.as_bytes()[0] - b'a') as f32;
            let r = (sq.as_bytes()[1] - b'1') as f32;
            let s = rect.width() / 8.0;
            rect.min + vec2((f + 0.5) * s, (7.0 - r + 0.5) * s)
        };
        let right = |h: &mut Harness<PocketApp>, a: Pos2, b: Pos2, m: Modifiers| {
            h.event(Event::ModifiersChanged(m));
            h.event(Event::PointerMoved(a));
            h.step();
            h.event(Event::PointerButton {
                pos: a,
                button: PointerButton::Secondary,
                pressed: true,
                modifiers: m,
            });
            h.step();
            for i in 1..=6 {
                h.event(Event::PointerMoved(a + (b - a) * (i as f32 / 6.0)));
                h.step();
            }
            h.event(Event::PointerButton {
                pos: b,
                button: PointerButton::Secondary,
                pressed: false,
                modifiers: m,
            });
            h.step();
            h.event(Event::ModifiersChanged(Modifiers::default()));
            h.step();
        };
        right(&mut h, at("f3"), at("g5"), Modifiers::default());
        right(&mut h, at("d1"), at("d8"), Modifiers::SHIFT);
        right(&mut h, at("f7"), at("f7"), Modifiers::default());
        right(&mut h, at("e5"), at("e5"), Modifiers::CTRL);
        right(&mut h, at("c7"), at("c7"), Modifiers::SHIFT);
        // Park the pointer outside the board so no hover effect shows.
        h.event(Event::PointerMoved(Pos2::new(5.0, 5.0)));
        h.run_ok();
        let img = h.render().expect("render");
        let name = format!(
            "drawing_premoves_1280x800_{}.png",
            if dark { "dark" } else { "light" }
        );
        img.save(out_dir().join(name)).unwrap();
    }
}
