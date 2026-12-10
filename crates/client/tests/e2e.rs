//! End-to-end: a real server and two real clients (network thread, protocol, store and UI).
//! Every user action goes through the UI — buttons, text fields and the board are
//! clicked or dragged with synthetic pointer events. No rendering, no GPU needed.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use client::PocketApp;
use client::app::Screen;
use client::i18n::Lang;
use client::net::ConnState;
use client::settings::{Settings, ViewMode};
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use protocol::{GameResult, GameStatus};

struct Server {
    rt: tokio::runtime::Runtime,
    running: Option<server::Running>,
    db: std::path::PathBuf,
}

impl Server {
    fn start(db: std::path::PathBuf, bind: SocketAddr) -> Server {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let running = rt
            .block_on(server::start(server::Config {
                bind,
                db_path: db.clone(),
                trust_proxy: false,
            }))
            .unwrap();
        Server {
            rt,
            running: Some(running),
            db,
        }
    }
    fn addr(&self) -> SocketAddr {
        self.running.as_ref().unwrap().addr
    }
    fn stop(mut self) -> std::path::PathBuf {
        let r = self.running.take().unwrap();
        self.rt.block_on(r.stop());
        self.db.clone()
    }
}

fn client<'a>(name: &str, addr: SocketAddr) -> Harness<'a, PocketApp> {
    let ctx = egui::Context::default();
    let settings = Settings {
        name: name.into(),
        language: Lang::En,
        server_url: format!("ws://{addr}/ws"),
        view_mode: ViewMode::Full,
        sound: false,
        do_not_disturb: true,
        ..Settings::default()
    };
    let app = PocketApp::new(&ctx, settings, true, false);
    Harness::builder()
        .with_size(vec2(1280.0, 800.0))
        .with_max_steps(4)
        .with_context_setup(|ctx| {
            client::theme::install_fonts(ctx);
            client::theme::apply(ctx);
        })
        .build_ui_state(
            |ui, app: &mut PocketApp| {
                app.logic(&ui.ctx().clone());
                client::ui::root(app, ui);
            },
            app,
        )
}

/// Steps both clients until `cond` holds (network events arrive on other threads).
fn pump(
    a: &mut Harness<PocketApp>,
    b: &mut Harness<PocketApp>,
    what: &str,
    cond: impl Fn(&PocketApp, &PocketApp) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        a.step();
        b.step();
        if cond(a.state(), b.state()) {
            // A couple more frames so the UI reflects the new state.
            a.step();
            b.step();
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for: {what}");
        std::thread::sleep(Duration::from_millis(15));
    }
}

fn connected(a: &PocketApp) -> bool {
    matches!(a.conn, ConnState::Connected) && a.store.me.is_some()
}

fn game_id(a: &PocketApp) -> Option<String> {
    match &a.ui.screen {
        Screen::Game(id) => Some(id.clone()),
        _ => None,
    }
}

fn ply(a: &PocketApp) -> usize {
    game_id(a)
        .and_then(|id| a.store.games.get(&id).map(|g| g.state.moves.len()))
        .unwrap_or(0)
}

/// Screen position of a square centre ("e2") on the client's board.
fn square(h: &Harness<PocketApp>, sq: &str, white_bottom: bool) -> Pos2 {
    let rect: Rect = h.get_by_label("Chessboard").rect();
    let f = (sq.as_bytes()[0] - b'a') as f32;
    let r = (sq.as_bytes()[1] - b'1') as f32;
    let (col, row) = if white_bottom {
        (f, 7.0 - r)
    } else {
        (7.0 - f, r)
    };
    let s = rect.width() / 8.0;
    rect.min + vec2((col + 0.5) * s, (row + 0.5) * s)
}

fn press(h: &Harness<PocketApp>, pos: Pos2, pressed: bool) {
    press_with(
        h,
        pos,
        pressed,
        PointerButton::Primary,
        Modifiers::default(),
    );
}

fn press_with(
    h: &Harness<PocketApp>,
    pos: Pos2,
    pressed: bool,
    button: PointerButton,
    modifiers: Modifiers,
) {
    h.event(Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers,
    });
}

/// Right click on a square (Shift etc. via `modifiers`).
fn right_click(h: &mut Harness<PocketApp>, sq: &str, white_bottom: bool, modifiers: Modifiers) {
    let p = square(h, sq, white_bottom);
    // Held down for the whole click, as on a real keyboard.
    h.event(Event::ModifiersChanged(modifiers));
    h.event(Event::PointerMoved(p));
    h.step();
    press_with(h, p, true, PointerButton::Secondary, modifiers);
    press_with(h, p, false, PointerButton::Secondary, modifiers);
    h.step();
    h.event(Event::ModifiersChanged(Modifiers::default()));
    h.step();
}

/// Drag with the right button: draws an arrow.
fn right_drag(h: &mut Harness<PocketApp>, from: &str, to: &str, white_bottom: bool) {
    let a = square(h, from, white_bottom);
    let b = square(h, to, white_bottom);
    h.event(Event::PointerMoved(a));
    h.step();
    press_with(h, a, true, PointerButton::Secondary, Modifiers::default());
    h.step();
    for i in 1..=6 {
        h.event(Event::PointerMoved(a + (b - a) * (i as f32 / 6.0)));
        h.step();
    }
    press_with(h, b, false, PointerButton::Secondary, Modifiers::default());
    h.step();
}

/// Click-click move.
fn click_move(h: &mut Harness<PocketApp>, from: &str, to: &str, white_bottom: bool) {
    for sq in [from, to] {
        let p = square(h, sq, white_bottom);
        h.event(Event::PointerMoved(p));
        press(h, p, true);
        press(h, p, false);
        h.step();
    }
}

/// Drag-and-drop move.
fn drag_move(h: &mut Harness<PocketApp>, from: &str, to: &str, white_bottom: bool) {
    let a = square(h, from, white_bottom);
    let b = square(h, to, white_bottom);
    h.event(Event::PointerMoved(a));
    h.step();
    press(h, a, true);
    h.step();
    for i in 1..=6 {
        h.event(Event::PointerMoved(a + (b - a) * (i as f32 / 6.0)));
        h.step();
    }
    press(h, b, false);
    h.step();
}

/// Alice creates a private room (white), Bob joins with the code; returns the game id.
fn start_game(alice: &mut Harness<PocketApp>, bob: &mut Harness<PocketApp>) -> String {
    pump(alice, bob, "both connected", |a, b| {
        connected(a) && connected(b)
    });
    alice
        .get_all_by_label("Create room")
        .next()
        .unwrap()
        .click();
    pump(alice, bob, "create form", |a, _| {
        a.ui.screen == Screen::CreateRoom
    });
    alice.get_by_label("Private").click();
    alice.get_by_label("White").click();
    alice.step();
    alice.get_by_label("Create room").click();
    pump(alice, bob, "room with invite code", |a, _| {
        a.store.my_rooms.iter().any(|r| r.code.is_some())
    });
    let code = alice.state().store.my_rooms[0].code.clone().unwrap();
    bob.get_by_label("Invite code").focus();
    bob.step();
    bob.get_by_label("Invite code").type_text(&code);
    bob.step();
    bob.get_all_by_label("Join").next().unwrap().click();
    pump(alice, bob, "both on the game screen", |a, b| {
        game_id(a).is_some() && game_id(b).is_some()
    });
    game_id(alice.state()).unwrap()
}

fn premoves(h: &Harness<PocketApp>, gid: &str) -> Vec<String> {
    h.state()
        .ui
        .premoves
        .get(gid)
        .map(|q| q.iter().map(|m| m.to_string()).collect())
        .unwrap_or_default()
}

fn steps(a: &mut Harness<PocketApp>, b: &mut Harness<PocketApp>, n: usize) {
    for _ in 0..n {
        a.step();
        b.step();
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn premoves_and_board_drawing() {
    let dir = tempfile::tempdir().unwrap();
    unsafe { std::env::set_var("POCKET_CHESS_CONFIG_DIR", dir.path().join("cfg")) };
    let srv = Server::start(dir.path().join("pm.db"), "127.0.0.1:0".parse().unwrap());
    let addr = srv.addr();
    let mut alice = client("Alice", addr);
    let mut bob = client("Bob", addr);
    let gid = start_game(&mut alice, &mut bob);

    // Drawing (Alice, any time): right click marks, Shift+right click recolours,
    // right drag draws an arrow, a left click clears everything.
    let board = client::board::board_id(&gid);
    use client::board::{Mark, MarkColor};
    let sq = |n: &str| chess_core::parse_sq(n).unwrap();
    right_click(&mut alice, "e4", true, Modifiers::default());
    assert_eq!(
        client::board::marks(&alice.ctx, board),
        [Mark::Square(sq("e4"), MarkColor::Orange)]
    );
    right_click(&mut alice, "e4", true, Modifiers::SHIFT);
    right_drag(&mut alice, "g1", "f3", true);
    assert_eq!(
        client::board::marks(&alice.ctx, board),
        [
            Mark::Square(sq("e4"), MarkColor::Green),
            Mark::Arrow(sq("g1"), sq("f3"), MarkColor::Orange)
        ]
    );
    let p = square(&alice, "a3", true);
    alice.event(Event::PointerMoved(p));
    press(&alice, p, true);
    press(&alice, p, false);
    alice.step();
    assert!(client::board::marks(&alice.ctx, board).is_empty());

    // Phone draw mode: the primary pointer draws instead of moving (it is Alice's turn).
    alice.state_mut().ui.draw_mode = true;
    drag_move(&mut alice, "e2", "e4", true);
    let p = square(&alice, "d4", true);
    alice.event(Event::PointerMoved(p));
    press(&alice, p, true);
    press(&alice, p, false);
    alice.step();
    assert_eq!(
        client::board::marks(&alice.ctx, board),
        [
            Mark::Arrow(sq("e2"), sq("e4"), MarkColor::Orange),
            Mark::Square(sq("d4"), MarkColor::Orange)
        ]
    );
    steps(&mut alice, &mut bob, 5);
    assert_eq!(ply(alice.state()), 0, "draw mode must not move pieces");
    alice.state_mut().ui.draw_mode = false;

    // Bob (black) premoves while Alice thinks; a right click cancels the queue.
    click_move(&mut bob, "b8", "c6", false);
    assert_eq!(premoves(&bob, &gid), ["b8c6"]);
    right_click(&mut bob, "a5", false, Modifiers::default());
    assert!(premoves(&bob, &gid).is_empty());
    assert!(client::board::marks(&bob.ctx, client::board::board_id(&gid)).is_empty());

    // A premove that turns out illegal (queen blocked by its own pawn) is dropped unplayed.
    drag_move(&mut bob, "d8", "h4", false);
    assert_eq!(premoves(&bob, &gid), ["d8h4"]);
    click_move(&mut alice, "f2", "f3", true);
    pump(&mut alice, &mut bob, "1. f3 seen by Bob", |_, b| {
        ply(b) == 1
    });
    steps(&mut alice, &mut bob, 10);
    assert!(premoves(&bob, &gid).is_empty());
    assert_eq!(ply(alice.state()), 1, "illegal premove must not be sent");

    // Bob replies by hand, then queues two premoves at once: …Qh4 is played as soon as
    // Alice moves (mate), the rest of the queue goes with the finished game.
    click_move(&mut bob, "e7", "e5", false);
    pump(&mut alice, &mut bob, "1... e5 seen by Alice", |a, _| {
        ply(a) == 2
    });
    drag_move(&mut bob, "d8", "h4", false);
    drag_move(&mut bob, "h4", "e1", false);
    assert_eq!(premoves(&bob, &gid), ["d8h4", "h4e1"]);
    drag_move(&mut alice, "g2", "g4", true);
    pump(&mut alice, &mut bob, "premove mates", |a, b| {
        [a, b].iter().all(|c| {
            c.store
                .games
                .get(&gid)
                .is_some_and(|g| g.state.status == GameStatus::Finished)
        })
    });
    let g = &alice.state().store.games[&gid].state;
    assert_eq!(g.moves, ["f2f3", "e7e5", "g2g4", "d8h4"]);
    assert_eq!(g.result, Some(GameResult::BlackWins));
    steps(&mut alice, &mut bob, 3);
    assert!(premoves(&bob, &gid).is_empty());

    drop(alice);
    drop(bob);
    srv.stop();
}

#[test]
fn two_clients_play_through_the_ui_and_survive_a_server_restart() {
    let dir = tempfile::tempdir().unwrap();
    // Settings files of both clients go to a temp dir, never the user's config.
    unsafe { std::env::set_var("POCKET_CHESS_CONFIG_DIR", dir.path().join("cfg")) };
    let srv = Server::start(dir.path().join("e2e.db"), "127.0.0.1:0".parse().unwrap());
    let addr = srv.addr();

    let mut alice = client("Alice", addr);
    let mut bob = client("Bob", addr);
    pump(&mut alice, &mut bob, "both connected", |a, b| {
        connected(a) && connected(b)
    });

    // Alice: Home → "Create room" → private, white → create.
    alice
        .get_all_by_label("Create room")
        .next()
        .unwrap()
        .click();
    pump(&mut alice, &mut bob, "create form", |a, _| {
        a.ui.screen == Screen::CreateRoom
    });
    alice.get_by_label("Private").click();
    alice.get_by_label("White").click();
    alice.step();
    alice.get_by_label("Create room").click();
    pump(&mut alice, &mut bob, "room with invite code", |a, _| {
        a.store.my_rooms.iter().any(|r| r.code.is_some())
    });
    let code = alice.state().store.my_rooms[0].code.clone().unwrap();

    // Bob types the code on Home and joins.
    bob.get_by_label("Invite code").focus();
    bob.step();
    bob.get_by_label("Invite code").type_text(&code);
    bob.step();
    bob.get_all_by_label("Join").next().unwrap().click();
    pump(&mut alice, &mut bob, "both on the game screen", |a, b| {
        game_id(a).is_some() && game_id(b).is_some()
    });
    let gid = game_id(alice.state()).unwrap();
    assert_eq!(game_id(bob.state()).as_deref(), Some(gid.as_str()));
    {
        let g = &alice.state().store.games[&gid].state;
        assert_eq!(g.white.name, "Alice");
        assert_eq!(g.black.name, "Bob");
        assert!(g.time.is_none(), "default is correspondence (no clock)");
    }

    // 1. f3 (click-click) … e5 (drag, Bob's board is flipped).
    click_move(&mut alice, "f2", "f3", true);
    pump(&mut alice, &mut bob, "1. f3 seen by Bob", |_, b| {
        ply(b) == 1
    });
    drag_move(&mut bob, "e7", "e5", false);
    pump(&mut alice, &mut bob, "1... e5 seen by Alice", |a, _| {
        ply(a) == 2
    });

    // An illegal move is ignored locally and nothing is sent.
    click_move(&mut alice, "e1", "e3", true);
    for _ in 0..10 {
        alice.step();
        bob.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(ply(alice.state()), 2);
    assert_eq!(ply(bob.state()), 2);
    // Clear the selection left by the illegal attempt (clicking the king again deselects).
    click_move(&mut alice, "e1", "e1", true);

    // Server restart in the middle of the game: both clients reconnect by themselves.
    let db = srv.stop();
    pump(
        &mut alice,
        &mut bob,
        "both notice the disconnect",
        |a, b| !matches!(a.conn, ConnState::Connected) && !matches!(b.conn, ConnState::Connected),
    );
    let srv = Server::start(db, addr);
    pump(&mut alice, &mut bob, "both reconnected", |a, b| {
        connected(a) && connected(b)
    });
    pump(&mut alice, &mut bob, "game state restored", |a, b| {
        ply(a) == 2 && ply(b) == 2
    });

    // 2. g4 Qh4# — fool's mate.
    drag_move(&mut alice, "g2", "g4", true);
    pump(&mut alice, &mut bob, "2. g4 seen by Bob", |_, b| {
        ply(b) == 3
    });
    click_move(&mut bob, "d8", "h4", false);
    pump(&mut alice, &mut bob, "game over on both sides", |a, b| {
        [a, b].iter().all(|c| {
            c.store
                .games
                .get(&gid)
                .is_some_and(|g| g.state.status == GameStatus::Finished)
        })
    });
    for c in [alice.state(), bob.state()] {
        let g = &c.store.games[&gid].state;
        assert_eq!(g.result, Some(GameResult::BlackWins));
        assert_eq!(g.reason, Some(protocol::EndReason::Checkmate));
        assert_eq!(g.moves, ["f2f3", "e7e5", "g2g4", "d8h4"]);
    }
    // The result is visible in the UI.
    alice
        .get_all_by_label_contains("checkmate")
        .next()
        .expect("result text on Alice's screen");

    drop(alice);
    drop(bob);
    srv.stop();
}
