//! End-to-end tests: real server on a random port, real WebSocket clients.

use futures_util::{SinkExt, StreamExt};
use protocol::*;
use server::{Config, Running};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn start(db: &Path) -> Running {
    server::start(Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        db_path: db.to_path_buf(),
        trust_proxy: false,
    })
    .await
    .unwrap()
}

struct Client {
    ws: Ws,
    next_id: u64,
    events: Vec<Event>,
    me: Me,
    key: String,
}

impl Client {
    async fn connect_raw(
        addr: std::net::SocketAddr,
        key: Option<String>,
        name: &str,
    ) -> Result<(Ws, ServerMsg), String> {
        let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/ws"))
            .await
            .map_err(|e| e.to_string())?;
        let hello = ClientMsg::Hello {
            protocol: PROTOCOL_VERSION,
            key,
            name: Some(name.into()),
            client_version: "test".into(),
        };
        ws.send(Message::text(serde_json::to_string(&hello).unwrap()))
            .await
            .unwrap();
        loop {
            let m = tokio::time::timeout(Duration::from_secs(5), ws.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            if let Message::Text(t) = m {
                return Ok((ws, serde_json::from_str(&t).unwrap()));
            }
        }
    }

    async fn new(addr: std::net::SocketAddr, name: &str) -> Client {
        let (ws, msg) = Self::connect_raw(addr, None, name).await.unwrap();
        let ServerMsg::Welcome { me, new_key, .. } = msg else {
            panic!("expected welcome, got {msg:?}")
        };
        Client {
            ws,
            next_id: 1,
            events: vec![],
            me,
            key: new_key.unwrap(),
        }
    }

    async fn login(addr: std::net::SocketAddr, key: &str) -> Client {
        let (ws, msg) = Self::connect_raw(addr, Some(key.into()), "").await.unwrap();
        let ServerMsg::Welcome { me, new_key, .. } = msg else {
            panic!("expected welcome, got {msg:?}")
        };
        assert!(new_key.is_none());
        Client {
            ws,
            next_id: 1,
            events: vec![],
            me,
            key: key.into(),
        }
    }

    async fn recv(&mut self) -> ServerMsg {
        loop {
            let m = tokio::time::timeout(Duration::from_secs(5), self.ws.next())
                .await
                .expect("timeout")
                .unwrap()
                .unwrap();
            if let Message::Text(t) = m {
                return serde_json::from_str(&t).unwrap();
            }
        }
    }

    async fn send_req(&mut self, cmd: Command) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let msg = ClientMsg::Req { id, cmd };
        self.ws
            .send(Message::text(serde_json::to_string(&msg).unwrap()))
            .await
            .unwrap();
        id
    }

    async fn wait_resp(&mut self, id: u64) -> Response {
        loop {
            match self.recv().await {
                ServerMsg::Resp { id: rid, result } if rid == id => return result,
                ServerMsg::Event { event } => self.events.push(event),
                _ => {}
            }
        }
    }

    async fn req(&mut self, cmd: Command) -> Response {
        let id = self.send_req(cmd).await;
        self.wait_resp(id).await
    }

    async fn ok(&mut self, cmd: Command) -> Option<Reply> {
        match self.req(cmd.clone()).await {
            Response::Ok { data } => data,
            Response::Err { code, message } => panic!("{cmd:?} failed: {code:?} {message}"),
        }
    }

    async fn err(&mut self, cmd: Command) -> ErrorCode {
        match self.req(cmd.clone()).await {
            Response::Ok { .. } => panic!("{cmd:?} unexpectedly succeeded"),
            Response::Err { code, .. } => code,
        }
    }

    /// Waits for an event matching `f` (checks already buffered events first).
    async fn wait_event<T>(&mut self, mut f: impl FnMut(&Event) -> Option<T>) -> T {
        if let Some(pos) = self.events.iter().position(|e| f(e).is_some()) {
            let e = self.events.remove(pos);
            return f(&e).unwrap();
        }
        loop {
            if let ServerMsg::Event { event } = self.recv().await {
                if let Some(v) = f(&event) {
                    return v;
                }
                self.events.push(event);
            }
        }
    }

    async fn game_version(&mut self, game: &str, version: u64) -> GameState {
        let g = game.to_string();
        self.wait_event(|e| match e {
            Event::Game { game } if game.id == g && game.version >= version => Some(game.clone()),
            _ => None,
        })
        .await
    }

    async fn mv(&mut self, game: &str, ply: u32, uci: &str) -> GameState {
        let cmd = Command::Move {
            game_id: game.into(),
            ply,
            uci: uci.into(),
            cmd_id: uuid::Uuid::new_v4().to_string(),
        };
        match self.ok(cmd).await {
            Some(Reply::Game { game }) => game,
            r => panic!("unexpected {r:?}"),
        }
    }
}

fn settings(vis: Visibility, color: ColorPref) -> RoomSettings {
    RoomSettings {
        visibility: vis,
        color,
        time: None,
    }
}

fn tmpdb() -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("test.db");
    (d, p)
}

/// Creates a game between two fresh clients. Returns (white, black, game_id).
async fn setup_game(
    addr: std::net::SocketAddr,
    time: Option<TimeControl>,
) -> (Client, Client, String) {
    let mut a = Client::new(addr, "Alice").await;
    let mut b = Client::new(addr, "Bob").await;
    let room = match a
        .ok(Command::CreateRoom {
            settings: RoomSettings {
                time,
                ..settings(Visibility::Private, ColorPref::White)
            },
        })
        .await
    {
        Some(Reply::Room { room }) => room,
        r => panic!("{r:?}"),
    };
    let game = match b
        .ok(Command::JoinByCode {
            code: room.code.unwrap(),
        })
        .await
    {
        Some(Reply::Game { game }) => game,
        r => panic!("{r:?}"),
    };
    assert_eq!(game.white.id, a.me.id);
    (a, b, game.id)
}

#[tokio::test]
async fn public_room_full_game_and_history() {
    let (_d, db) = tmpdb();
    let srv = start(&db).await;
    let mut a = Client::new(srv.addr, "Alice").await;
    let mut b = Client::new(srv.addr, "Bob").await;
    b.ok(Command::WatchLobby { on: true }).await;
    b.wait_event(|e| matches!(e, Event::Lobby { rooms } if rooms.is_empty()).then_some(()))
        .await;

    let room = match a
        .ok(Command::CreateRoom {
            settings: settings(Visibility::Public, ColorPref::Black),
        })
        .await
    {
        Some(Reply::Room { room }) => room,
        r => panic!("{r:?}"),
    };
    // Lobby updates automatically and hides the code.
    let listed = b
        .wait_event(|e| match e {
            Event::Lobby { rooms } if !rooms.is_empty() => Some(rooms.clone()),
            _ => None,
        })
        .await;
    assert_eq!(listed[0].id, room.id);
    assert!(listed[0].code.is_none());

    let game = match b
        .ok(Command::JoinRoom {
            room_id: room.id.clone(),
        })
        .await
    {
        Some(Reply::Game { game }) => game,
        r => panic!("{r:?}"),
    };
    assert_eq!(game.white.id, b.me.id, "creator asked for black");
    a.wait_event(|e| matches!(e, Event::RoomJoined { .. }).then_some(()))
        .await;
    b.wait_event(|e| matches!(e, Event::Lobby { rooms } if rooms.is_empty()).then_some(()))
        .await;

    let gid = game.id.clone();
    b.mv(&gid, 0, "f2f3").await;
    a.mv(&gid, 1, "e7e5").await;
    b.mv(&gid, 2, "g2g4").await;
    let fin = a.mv(&gid, 3, "d8h4").await;
    assert_eq!(fin.status, GameStatus::Finished);
    assert_eq!(fin.result, Some(GameResult::BlackWins));
    assert_eq!(fin.reason, Some(EndReason::Checkmate));
    let seen = b.game_version(&gid, fin.version).await;
    assert_eq!(seen.result, Some(GameResult::BlackWins));

    // Further moves are rejected.
    assert_eq!(
        b.err(Command::Move {
            game_id: gid.clone(),
            ply: 4,
            uci: "a2a3".into(),
            cmd_id: "x".into()
        })
        .await,
        ErrorCode::GameOver
    );

    let hist = match a
        .ok(Command::History {
            before: None,
            limit: 10,
        })
        .await
    {
        Some(Reply::History { games }) => games,
        r => panic!("{r:?}"),
    };
    assert_eq!(hist.len(), 1);
    assert_eq!(hist[0].ply, 4);
    srv.stop().await;
}

#[tokio::test]
async fn private_rooms_are_hidden_and_protected() {
    let (_d, db) = tmpdb();
    let srv = start(&db).await;
    let mut a = Client::new(srv.addr, "Alice").await;
    let mut c = Client::new(srv.addr, "Carol").await;
    let room = match a
        .ok(Command::CreateRoom {
            settings: settings(Visibility::Private, ColorPref::Random),
        })
        .await
    {
        Some(Reply::Room { room }) => room,
        r => panic!("{r:?}"),
    };
    c.ok(Command::WatchLobby { on: true }).await;
    let lobby = c
        .wait_event(|e| match e {
            Event::Lobby { rooms } => Some(rooms.clone()),
            _ => None,
        })
        .await;
    assert!(lobby.is_empty(), "private room must not be listed");
    assert_eq!(
        c.err(Command::JoinRoom {
            room_id: room.id.clone()
        })
        .await,
        ErrorCode::NotFound
    );
    assert_eq!(
        c.err(Command::JoinByCode {
            code: "WRONGCOD".into()
        })
        .await,
        ErrorCode::NotFound
    );
    assert_eq!(
        c.err(Command::CancelRoom {
            room_id: room.id.clone()
        })
        .await,
        ErrorCode::Forbidden
    );
    assert_eq!(
        a.err(Command::JoinByCode {
            code: room.code.clone().unwrap()
        })
        .await,
        ErrorCode::Conflict
    );

    // Lower-case and dashed code also works.
    let code = format_code(&room.code.unwrap()).to_lowercase();
    let game = match c.ok(Command::JoinByCode { code }).await {
        Some(Reply::Game { game }) => game,
        r => panic!("{r:?}"),
    };
    // Outsiders cannot read the game.
    let mut d = Client::new(srv.addr, "Dave").await;
    assert_eq!(
        d.err(Command::GetGame {
            game_id: game.id.clone()
        })
        .await,
        ErrorCode::NotFound
    );
    assert_eq!(
        d.err(Command::Move {
            game_id: game.id.clone(),
            ply: 0,
            uci: "e2e4".into(),
            cmd_id: "z".into()
        })
        .await,
        ErrorCode::NotFound
    );
    srv.stop().await;
}

#[tokio::test]
async fn cancel_empty_room() {
    let (_d, db) = tmpdb();
    let srv = start(&db).await;
    let mut a = Client::new(srv.addr, "Alice").await;
    let room = match a
        .ok(Command::CreateRoom {
            settings: settings(Visibility::Public, ColorPref::White),
        })
        .await
    {
        Some(Reply::Room { room }) => room,
        r => panic!("{r:?}"),
    };
    a.ok(Command::CancelRoom {
        room_id: room.id.clone(),
    })
    .await;
    a.wait_event(|e| match e {
        Event::MyRooms { rooms } if rooms.is_empty() => Some(()),
        _ => None,
    })
    .await;
    let mut b = Client::new(srv.addr, "Bob").await;
    assert_eq!(
        b.err(Command::JoinRoom { room_id: room.id }).await,
        ErrorCode::NotFound
    );
    srv.stop().await;
}

#[tokio::test]
async fn move_validation_and_idempotency() {
    let (_d, db) = tmpdb();
    let srv = start(&db).await;
    let (mut w, mut b, gid) = setup_game(srv.addr, None).await;
    let mv = |ply: u32, uci: &str, cmd: &str| Command::Move {
        game_id: gid.clone(),
        ply,
        uci: uci.into(),
        cmd_id: cmd.into(),
    };

    assert_eq!(w.err(mv(0, "e2e5", "c1")).await, ErrorCode::IllegalMove);
    assert_eq!(w.err(mv(0, "zz", "c2")).await, ErrorCode::BadRequest);
    assert_eq!(
        b.err(mv(0, "e7e5", "c3")).await,
        ErrorCode::NotYourTurn,
        "black cannot move first"
    );
    assert_eq!(
        b.err(mv(0, "e2e4", "c4")).await,
        ErrorCode::NotYourTurn,
        "cannot move opponent's piece"
    );

    let g1 = match w.ok(mv(0, "e2e4", "same")).await {
        Some(Reply::Game { game }) => game,
        r => panic!("{r:?}"),
    };
    // Retrying the very same command does not apply it twice.
    let g2 = match w.ok(mv(0, "e2e4", "same")).await {
        Some(Reply::Game { game }) => game,
        r => panic!("{r:?}"),
    };
    assert_eq!(g1.moves, g2.moves);
    assert_eq!(g2.moves.len(), 1);
    // Two moves in a row.
    assert_eq!(w.err(mv(1, "d2d4", "c5")).await, ErrorCode::NotYourTurn);
    // Stale ply from black.
    assert_eq!(b.err(mv(0, "e7e5", "c6")).await, ErrorCode::Stale);
    b.mv(&gid, 1, "e7e5").await;

    // Conflicting concurrent commands: white sends two different moves at once.
    let id1 = w.send_req(mv(2, "g1f3", "p1")).await;
    let id2 = w.send_req(mv(2, "b1c3", "p2")).await;
    let r1 = w.wait_resp(id1).await;
    let r2 = w.wait_resp(id2).await;
    let oks = [&r1, &r2]
        .iter()
        .filter(|r| matches!(r, Response::Ok { .. }))
        .count();
    assert_eq!(
        oks, 1,
        "exactly one of the conflicting moves wins: {r1:?} {r2:?}"
    );
    let snap = match b
        .ok(Command::GetGame {
            game_id: gid.clone(),
        })
        .await
    {
        Some(Reply::Game { game }) => game,
        r => panic!("{r:?}"),
    };
    assert_eq!(snap.moves.len(), 3);

    // Both players racing on the same ply: black's move vs white's resign.
    srv.stop().await;
}

#[tokio::test]
async fn draw_offer_decline_accept_and_claim() {
    let (_d, db) = tmpdb();
    let srv = start(&db).await;
    let (mut w, mut b, gid) = setup_game(srv.addr, None).await;
    w.mv(&gid, 0, "g1f3").await;
    w.ok(Command::OfferDraw {
        game_id: gid.clone(),
    })
    .await;
    let g = b
        .wait_event(|e| match e {
            Event::Game { game } if game.draw_offer == Some(Color::White) => Some(game.clone()),
            _ => None,
        })
        .await;
    assert_eq!(g.status, GameStatus::Active);
    b.ok(Command::DeclineDraw {
        game_id: gid.clone(),
    })
    .await;
    // Offering again at the same ply is refused (anti-spam).
    assert_eq!(
        w.err(Command::OfferDraw {
            game_id: gid.clone()
        })
        .await,
        ErrorCode::RateLimited
    );
    assert_eq!(
        b.err(Command::ClaimDraw {
            game_id: gid.clone()
        })
        .await,
        ErrorCode::Conflict
    );

    // Threefold repetition claim.
    let seq = ["g8f6", "f3g1", "f6g8", "g1f3", "g8f6", "f3g1", "f6g8"];
    for (ply, m) in (1..).zip(seq) {
        let c = if ply % 2 == 0 { &mut w } else { &mut b };
        c.mv(&gid, ply, m).await;
    }
    // Start position (white to move) now occurred 3 times.
    match w
        .ok(Command::ClaimDraw {
            game_id: gid.clone(),
        })
        .await
    {
        Some(Reply::Game { game }) => {
            assert_eq!(game.result, Some(GameResult::Draw));
            assert_eq!(game.reason, Some(EndReason::ThreefoldRepetition));
        }
        r => panic!("{r:?}"),
    }

    // Agreement in a second game.
    let (mut w, mut b, gid) = setup_game(srv.addr, None).await;
    b.err(Command::AcceptDraw {
        game_id: gid.clone(),
    })
    .await;
    w.ok(Command::OfferDraw {
        game_id: gid.clone(),
    })
    .await;
    match b
        .ok(Command::AcceptDraw {
            game_id: gid.clone(),
        })
        .await
    {
        Some(Reply::Game { game }) => assert_eq!(game.reason, Some(EndReason::Agreement)),
        r => panic!("{r:?}"),
    }
    srv.stop().await;
}

#[tokio::test]
async fn resign_and_rematch() {
    let (_d, db) = tmpdb();
    let srv = start(&db).await;
    let (mut w, mut b, gid) = setup_game(srv.addr, Some(TimeControl::minutes(5, 3))).await;
    assert_eq!(
        w.err(Command::Rematch {
            game_id: gid.clone()
        })
        .await,
        ErrorCode::Conflict,
        "game not over yet"
    );
    match b
        .ok(Command::Resign {
            game_id: gid.clone(),
        })
        .await
    {
        Some(Reply::Game { game }) => {
            assert_eq!(game.result, Some(GameResult::WhiteWins));
            assert_eq!(game.reason, Some(EndReason::Resignation));
        }
        r => panic!("{r:?}"),
    }
    assert!(
        b.ok(Command::Rematch {
            game_id: gid.clone()
        })
        .await
        .is_none()
    );
    w.wait_event(|e| match e {
        Event::Game { game } if game.rematch_offer == Some(Color::Black) => Some(()),
        _ => None,
    })
    .await;
    let new_game = match w
        .ok(Command::Rematch {
            game_id: gid.clone(),
        })
        .await
    {
        Some(Reply::Game { game }) => game,
        r => panic!("{r:?}"),
    };
    assert_eq!(new_game.white.id, b.me.id, "colours swap");
    assert_eq!(new_game.time, Some(TimeControl::minutes(5, 3)));
    assert_eq!(
        w.err(Command::Rematch {
            game_id: gid.clone()
        })
        .await,
        ErrorCode::Conflict
    );
    srv.stop().await;
}

#[tokio::test]
async fn reconnect_and_server_restart_keep_game() {
    let (_d, db) = tmpdb();
    let srv = start(&db).await;
    let (mut w, mut b, gid) = setup_game(srv.addr, None).await;
    w.mv(&gid, 0, "e2e4").await;
    b.mv(&gid, 1, "c7c5").await;
    let (wk, bk) = (w.key.clone(), b.key.clone());
    drop(w);
    drop(b);
    srv.stop().await;

    let srv = start(&db).await;
    let mut w = Client::login(srv.addr, &wk).await;
    let games = w
        .wait_event(|e| match e {
            Event::ActiveGames { games } => Some(games.clone()),
            _ => None,
        })
        .await;
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].ply, 2);
    let mut b = Client::login(srv.addr, &bk).await;
    w.mv(&gid, 2, "g1f3").await;
    let g = b.game_version(&gid, 0).await;
    assert_eq!(g.moves, vec!["e2e4", "c7c5", "g1f3"]);

    // Bad key is refused.
    let (_, msg) = Client::connect_raw(srv.addr, Some("NOPE".into()), "")
        .await
        .unwrap();
    assert!(matches!(
        msg,
        ServerMsg::Fatal {
            code: ErrorCode::Unauthorized,
            ..
        }
    ));
    srv.stop().await;
}

#[tokio::test]
async fn rotate_key_and_rename() {
    let (_d, db) = tmpdb();
    let srv = start(&db).await;
    let mut a = Client::new(srv.addr, "Alice").await;
    let old = a.key.clone();
    let new = match a.ok(Command::RotateKey).await {
        Some(Reply::Key { key }) => key,
        r => panic!("{r:?}"),
    };
    let (_, msg) = Client::connect_raw(srv.addr, Some(old), "").await.unwrap();
    assert!(matches!(
        msg,
        ServerMsg::Fatal {
            code: ErrorCode::Unauthorized,
            ..
        }
    ));
    let mut a2 = Client::login(srv.addr, &new).await;
    assert_eq!(a2.me.id, a.me.id, "profile restored on another device");
    match a2
        .ok(Command::SetName {
            name: " Alice  B ".into(),
        })
        .await
    {
        Some(Reply::Me { me }) => assert_eq!(me.name, "Alice B"),
        r => panic!("{r:?}"),
    }
    assert_eq!(
        a2.err(Command::SetName { name: "".into() }).await,
        ErrorCode::BadRequest
    );
    srv.stop().await;
}

#[tokio::test]
async fn clock_timeout_is_enforced_by_server() {
    let (_d, db) = tmpdb();
    let srv = start(&db).await;
    let (mut w, mut b, gid) = setup_game(srv.addr, Some(TimeControl::minutes(3, 0))).await;
    let g = w.mv(&gid, 0, "e2e4").await;
    assert_eq!(
        g.clock.unwrap().running,
        None,
        "clock starts after both sides moved"
    );
    let g = b.mv(&gid, 1, "e7e5").await;
    assert_eq!(g.clock.unwrap().running, Some(Color::White));
    let (wk, bk) = (w.key.clone(), b.key.clone());
    drop(w);
    drop(b);
    srv.stop().await;

    // Simulate white being almost out of time, then restart.
    {
        let pool = server::open_db(&db).await.unwrap();
        sqlx::query("UPDATE games SET white_ms = 300 WHERE id = ?")
            .bind(&gid)
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
    }
    let srv = start(&db).await;
    let mut b = Client::login(srv.addr, &bk).await;
    // Nobody moves: the server flags white on its own. The flag can fall before or after Bob's
    // login (300 ms left; slow CI machines take longer than that to connect), so — like the
    // real client after a reconnect — ask for the game instead of waiting for a broadcast.
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let g = loop {
        match b
            .ok(Command::GetGame {
                game_id: gid.clone(),
            })
            .await
        {
            Some(Reply::Game { game }) if game.status == GameStatus::Finished => break game,
            Some(Reply::Game { .. }) => {}
            other => panic!("unexpected reply: {other:?}"),
        }
        assert!(
            std::time::Instant::now() < deadline,
            "server never flagged white"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(g.result, Some(GameResult::BlackWins));
    assert_eq!(g.reason, Some(EndReason::Timeout));
    assert_eq!(g.clock.unwrap().white_ms, 0);
    let mut w = Client::login(srv.addr, &wk).await;
    assert_eq!(
        w.err(Command::Move {
            game_id: gid.clone(),
            ply: 2,
            uci: "g1f3".into(),
            cmd_id: "late".into()
        })
        .await,
        ErrorCode::GameOver
    );
    srv.stop().await;
}

#[tokio::test]
async fn friends_presence_and_invites() {
    let (_d, db) = tmpdb();
    let srv = start(&db).await;
    let mut a = Client::new(srv.addr, "Alice").await;
    let mut b = Client::new(srv.addr, "Bob").await;
    assert_eq!(
        a.err(Command::AddFriend {
            code: a.me.friend_code.clone()
        })
        .await,
        ErrorCode::BadRequest
    );
    assert_eq!(
        a.err(Command::AddFriend {
            code: "NOSUCHCD".into()
        })
        .await,
        ErrorCode::NotFound
    );
    a.ok(Command::AddFriend {
        code: b.me.friend_code.to_lowercase(),
    })
    .await;
    b.wait_event(|e| matches!(e, Event::FriendRequest { .. }).then_some(()))
        .await;
    // Not friends yet: invite refused.
    let s = settings(Visibility::Private, ColorPref::White);
    assert_eq!(
        a.err(Command::InviteFriend {
            user_id: b.me.id.clone(),
            settings: s
        })
        .await,
        ErrorCode::Forbidden
    );
    b.ok(Command::AcceptFriend {
        user_id: a.me.id.clone(),
    })
    .await;
    let data = match a.ok(Command::Friends).await {
        Some(Reply::Friends { data }) => data,
        r => panic!("{r:?}"),
    };
    assert_eq!(data.friends.len(), 1);
    assert_eq!(data.friends[0].state, FriendState::Friend);
    assert!(data.friends[0].online);

    // Invite → decline.
    let room = match a
        .ok(Command::InviteFriend {
            user_id: b.me.id.clone(),
            settings: s,
        })
        .await
    {
        Some(Reply::Room { room }) => room,
        r => panic!("{r:?}"),
    };
    let inv = b
        .wait_event(|e| match e {
            Event::Invited { room } => Some(room.clone()),
            _ => None,
        })
        .await;
    assert_eq!(inv.id, room.id);
    b.ok(Command::DeclineInvite {
        room_id: room.id.clone(),
    })
    .await;
    a.wait_event(|e| matches!(e, Event::InviteDeclined { .. }).then_some(()))
        .await;

    // Invite → accept.
    let room = match a
        .ok(Command::InviteFriend {
            user_id: b.me.id.clone(),
            settings: s,
        })
        .await
    {
        Some(Reply::Room { room }) => room,
        r => panic!("{r:?}"),
    };
    let mut c = Client::new(srv.addr, "Carol").await;
    assert_eq!(
        c.err(Command::JoinRoom {
            room_id: room.id.clone()
        })
        .await,
        ErrorCode::NotFound,
        "reserved for Bob"
    );
    let g = match b
        .ok(Command::JoinRoom {
            room_id: room.id.clone(),
        })
        .await
    {
        Some(Reply::Game { game }) => game,
        r => panic!("{r:?}"),
    };
    assert_eq!(g.white.id, a.me.id);

    // Presence: Bob disconnects, Alice is told.
    drop(b);
    let bid = g.black.id.clone();
    a.wait_event(|e| match e {
        Event::Presence {
            user_id,
            online: false,
        } if *user_id == bid => Some(()),
        _ => None,
    })
    .await;
    let data = match a.ok(Command::Friends).await {
        Some(Reply::Friends { data }) => data,
        r => panic!("{r:?}"),
    };
    assert_eq!(data.recent.len(), 1);
    a.ok(Command::RemoveFriend {
        user_id: bid.clone(),
    })
    .await;
    // Re-adding a recent opponent by id works; a stranger cannot be added by id.
    a.ok(Command::AddFriendUser { user_id: bid }).await;
    let carol = c.me.id.clone();
    assert_eq!(
        a.err(Command::AddFriendUser { user_id: carol }).await,
        ErrorCode::Forbidden
    );
    srv.stop().await;
}

#[tokio::test]
async fn rate_limit_and_garbage() {
    let (_d, db) = tmpdb();
    let srv = start(&db).await;
    let mut a = Client::new(srv.addr, "Alice").await;
    let mut ids = vec![];
    for _ in 0..80 {
        ids.push(a.send_req(Command::Friends).await);
    }
    let mut limited = 0;
    for id in ids {
        if let Response::Err {
            code: ErrorCode::RateLimited,
            ..
        } = a.wait_resp(id).await
        {
            limited += 1;
        }
    }
    assert!(limited > 0, "burst must be rate limited");
    // Garbage does not crash the session.
    a.ws.send(Message::text("{not json")).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert!(matches!(a.req(Command::Friends).await, Response::Ok { .. }));
    // Invalid name on account creation.
    let (_, msg) = Client::connect_raw(srv.addr, None, "   ").await.unwrap();
    assert!(matches!(
        msg,
        ServerMsg::Fatal {
            code: ErrorCode::BadRequest,
            ..
        }
    ));
    srv.stop().await;
}

#[tokio::test]
async fn health_endpoint() {
    let (_d, db) = tmpdb();
    let srv = start(&db).await;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut s = TcpStream::connect(srv.addr).await.unwrap();
    s.write_all(b"GET /health HTTP/1.0\r\n\r\n").await.unwrap();
    let mut buf = String::new();
    s.read_to_string(&mut buf).await.unwrap();
    assert!(
        buf.starts_with("HTTP/1.0 200") || buf.starts_with("HTTP/1.1 200"),
        "{buf}"
    );
    srv.stop().await;
}
