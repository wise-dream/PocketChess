//! Authoritative game server state.
//!
//! All mutating operations run while holding the single `Core` mutex, so commands for a
//! game are strictly serialised. Every change is written to SQLite in one transaction
//! *before* the in-memory state is replaced and before anybody is notified, so a
//! confirmed move is never lost by a crash or restart.

use crate::util::{hash_key, new_account_key, new_id, now_ms, random_code};
use chess_core::{Color, EndReason, Game, GameResult};
use protocol::*;
use sqlx::{Row, SqlitePool, sqlite::SqliteRow};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::mpsc;

pub const MAX_OPEN_ROOMS_PER_USER: i64 = 5;
pub const MAX_ACTIVE_GAMES_PER_USER: usize = 100;
pub const LOBBY_LIMIT: i64 = 100;

#[derive(Debug, Clone)]
pub struct ApiError {
    pub code: ErrorCode,
    pub message: String,
}

impl ApiError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        ApiError {
            code,
            message: message.into(),
        }
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        tracing::error!("database error: {e}");
        ApiError::new(ErrorCode::Internal, "database error")
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

fn err<T>(code: ErrorCode, msg: &str) -> ApiResult<T> {
    Err(ApiError::new(code, msg))
}

/// One live WebSocket connection.
pub struct Conn {
    pub id: u64,
    pub tx: mpsc::Sender<Arc<str>>,
    pub lobby: bool,
}

#[derive(Clone, Debug)]
pub struct GameRow {
    pub id: String,
    pub white_id: String,
    pub black_id: String,
    pub tc: Option<TimeControl>,
    pub status: GameStatus,
    pub result: Option<GameResult>,
    pub reason: Option<EndReason>,
    pub white_ms: Option<i64>,
    pub black_ms: Option<i64>,
    pub turn_started_at: Option<i64>,
    pub draw_offer: Option<Color>,
    pub rematch_offer: Option<Color>,
    pub rematch_game_id: Option<String>,
    pub version: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub ended_at: Option<i64>,
}

impl GameRow {
    fn player_id(&self, c: Color) -> &str {
        match c {
            Color::White => &self.white_id,
            Color::Black => &self.black_id,
        }
    }
    fn color_of(&self, user: &str) -> Option<Color> {
        if self.white_id == user {
            Some(Color::White)
        } else if self.black_id == user {
            Some(Color::Black)
        } else {
            None
        }
    }
    fn ms_mut(&mut self, c: Color) -> &mut Option<i64> {
        match c {
            Color::White => &mut self.white_ms,
            Color::Black => &mut self.black_ms,
        }
    }
    fn ms(&self, c: Color) -> Option<i64> {
        match c {
            Color::White => self.white_ms,
            Color::Black => self.black_ms,
        }
    }
}

#[derive(Clone)]
pub struct LiveGame {
    pub row: GameRow,
    pub game: Game,
    /// cmd_id → ply at which the move was applied (idempotency).
    pub cmd_ids: HashMap<String, usize>,
    /// Ply at which each side last offered a draw (anti-spam).
    pub last_draw_offer: [Option<usize>; 2],
}

fn color_idx(c: Color) -> usize {
    match c {
        Color::White => 0,
        Color::Black => 1,
    }
}

impl LiveGame {
    /// Remaining time of `c` at `now`.
    fn remaining(&self, c: Color, now: i64) -> Option<i64> {
        self.row.tc?;
        let base = self.row.ms(c)?;
        match (self.running(), self.row.turn_started_at) {
            (Some(r), Some(ts)) if r == c => Some((base - (now - ts)).max(0)),
            _ => Some(base),
        }
    }
    fn running(&self) -> Option<Color> {
        if self.row.status == GameStatus::Active
            && self.row.tc.is_some()
            && self.row.turn_started_at.is_some()
        {
            Some(self.game.side_to_move())
        } else {
            None
        }
    }
    fn clock(&self, now: i64) -> Option<ClockState> {
        self.row.tc?;
        Some(ClockState {
            white_ms: self.remaining(Color::White, now)? as u64,
            black_ms: self.remaining(Color::Black, now)? as u64,
            running: self.running(),
        })
    }
    /// Finishes the game in memory (caller persists).
    fn finish(&mut self, result: GameResult, reason: EndReason, now: i64) {
        if let Some(c) = self.running() {
            let rem = self.remaining(c, now);
            *self.row.ms_mut(c) = rem;
        }
        self.row.turn_started_at = None;
        self.row.status = GameStatus::Finished;
        self.row.result = Some(result);
        self.row.reason = Some(reason);
        self.row.ended_at = Some(now);
        self.row.draw_offer = None;
        self.touch(now);
    }
    fn touch(&mut self, now: i64) {
        self.row.version += 1;
        self.row.updated_at = now;
    }
    /// If the side to move has run out of time, ends the game. Returns true if it did.
    fn check_flag(&mut self, now: i64) -> bool {
        let Some(c) = self.running() else {
            return false;
        };
        if self.remaining(c, now) != Some(0) {
            return false;
        }
        let winner = c.opposite();
        if self.game.can_mate(winner) {
            self.finish(GameResult::win_for(winner), EndReason::Timeout, now);
        } else {
            self.finish(
                GameResult::Draw,
                EndReason::TimeoutInsufficientMaterial,
                now,
            );
        }
        true
    }
}

fn color_str(c: Option<Color>) -> Option<&'static str> {
    c.map(|c| c.as_str())
}

fn parse_color(s: Option<String>) -> Option<Color> {
    s.and_then(|s| Color::parse(&s))
}

fn row_to_game(r: &SqliteRow) -> Result<GameRow, sqlx::Error> {
    let initial: Option<i64> = r.try_get("initial_ms")?;
    let inc: Option<i64> = r.try_get("increment_ms")?;
    let status: String = r.try_get("status")?;
    Ok(GameRow {
        id: r.try_get("id")?,
        white_id: r.try_get("white_id")?,
        black_id: r.try_get("black_id")?,
        tc: initial.map(|i| TimeControl {
            initial_ms: i as u64,
            increment_ms: inc.unwrap_or(0) as u64,
        }),
        status: if status == "active" {
            GameStatus::Active
        } else {
            GameStatus::Finished
        },
        result: r
            .try_get::<Option<String>, _>("result")?
            .and_then(|s| GameResult::parse_pgn(&s)),
        reason: r
            .try_get::<Option<String>, _>("reason")?
            .and_then(|s| EndReason::parse(&s)),
        white_ms: r.try_get("white_ms")?,
        black_ms: r.try_get("black_ms")?,
        turn_started_at: r.try_get("turn_started_at")?,
        draw_offer: parse_color(r.try_get("draw_offer")?),
        rematch_offer: parse_color(r.try_get("rematch_offer")?),
        rematch_game_id: r.try_get("rematch_game_id")?,
        version: r.try_get("version")?,
        created_at: r.try_get("created_at")?,
        updated_at: r.try_get("updated_at")?,
        ended_at: r.try_get("ended_at")?,
    })
}

async fn insert_game(tx: &mut sqlx::SqliteConnection, g: &GameRow) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO games (id, white_id, black_id, initial_ms, increment_ms, status, result, reason,
            white_ms, black_ms, turn_started_at, draw_offer, rematch_offer, rematch_game_id, version,
            created_at, updated_at, ended_at)
         VALUES (?, ?, ?, ?, ?, 'active', NULL, NULL, ?, ?, NULL, NULL, NULL, NULL, ?, ?, ?, NULL)",
    )
    .bind(&g.id)
    .bind(&g.white_id)
    .bind(&g.black_id)
    .bind(g.tc.map(|t| t.initial_ms as i64))
    .bind(g.tc.map(|t| t.increment_ms as i64))
    .bind(g.white_ms)
    .bind(g.black_ms)
    .bind(g.version)
    .bind(g.created_at)
    .bind(g.updated_at)
    .execute(tx)
    .await?;
    Ok(())
}

async fn update_game(tx: &mut sqlx::SqliteConnection, g: &GameRow) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE games SET status = ?, result = ?, reason = ?, white_ms = ?, black_ms = ?,
            turn_started_at = ?, draw_offer = ?, rematch_offer = ?, rematch_game_id = ?,
            version = ?, updated_at = ?, ended_at = ?
         WHERE id = ?",
    )
    .bind(if g.status == GameStatus::Active {
        "active"
    } else {
        "finished"
    })
    .bind(g.result.map(|r| r.pgn()))
    .bind(g.reason.map(|r| r.as_str()))
    .bind(g.white_ms)
    .bind(g.black_ms)
    .bind(g.turn_started_at)
    .bind(color_str(g.draw_offer))
    .bind(color_str(g.rematch_offer))
    .bind(&g.rematch_game_id)
    .bind(g.version)
    .bind(g.updated_at)
    .bind(g.ended_at)
    .bind(&g.id)
    .execute(tx)
    .await?;
    Ok(())
}

pub struct Core {
    pub db: SqlitePool,
    conns: HashMap<String, Vec<Conn>>,
    /// All active games (loaded at startup, added on creation, removed when finished).
    games: HashMap<String, LiveGame>,
    names: HashMap<String, String>,
    next_conn: u64,
}

impl Core {
    /// Loads all active games from the database.
    pub async fn load(db: SqlitePool) -> anyhow::Result<Core> {
        let mut core = Core {
            db,
            conns: HashMap::new(),
            games: HashMap::new(),
            names: HashMap::new(),
            next_conn: 1,
        };
        let rows = sqlx::query("SELECT * FROM games WHERE status = 'active'")
            .fetch_all(&core.db)
            .await?;
        let now = now_ms();
        for r in rows {
            let mut row = row_to_game(&r)?;
            let lg = core.load_moves(row.clone()).await?;
            // Clocks do not run while the server is down: restart the running clock now.
            if lg.running().is_some() {
                row.turn_started_at = Some(now);
                sqlx::query("UPDATE games SET turn_started_at = ? WHERE id = ?")
                    .bind(now)
                    .bind(&row.id)
                    .execute(&core.db)
                    .await?;
            }
            let lg = LiveGame { row, ..lg };
            core.games.insert(lg.row.id.clone(), lg);
        }
        tracing::info!(active_games = core.games.len(), "game state loaded");
        Ok(core)
    }

    async fn load_moves(&self, row: GameRow) -> anyhow::Result<LiveGame> {
        let moves = sqlx::query("SELECT uci, cmd_id FROM moves WHERE game_id = ? ORDER BY ply")
            .bind(&row.id)
            .fetch_all(&self.db)
            .await?;
        let mut game = Game::new();
        let mut cmd_ids = HashMap::new();
        for (i, m) in moves.iter().enumerate() {
            let uci: String = m.try_get("uci")?;
            game.play_uci(&uci)
                .map_err(|e| anyhow::anyhow!("corrupt game {}: move {uci}: {e}", row.id))?;
            cmd_ids.insert(m.try_get::<String, _>("cmd_id")?, i);
        }
        Ok(LiveGame {
            row,
            game,
            cmd_ids,
            last_draw_offer: [None, None],
        })
    }

    // ------------------------------------------------------------------ connections

    pub fn add_conn(&mut self, user: &str, tx: mpsc::Sender<Arc<str>>) -> (u64, bool) {
        let id = self.next_conn;
        self.next_conn += 1;
        let list = self.conns.entry(user.to_string()).or_default();
        let first = list.is_empty();
        list.push(Conn {
            id,
            tx,
            lobby: false,
        });
        (id, first)
    }

    /// Returns true if the user went offline.
    pub fn remove_conn(&mut self, user: &str, conn: u64) -> bool {
        if let Some(list) = self.conns.get_mut(user) {
            list.retain(|c| c.id != conn);
            if list.is_empty() {
                self.conns.remove(user);
                return true;
            }
        }
        false
    }

    pub fn is_online(&self, user: &str) -> bool {
        self.conns.contains_key(user)
    }

    pub fn send(&self, user: &str, msg: &ServerMsg) {
        if let Some(list) = self.conns.get(user) {
            let text: Arc<str> = serde_json::to_string(msg).expect("serialize").into();
            for c in list {
                // A full queue means the client is not reading; it is dropped by the
                // connection task's keepalive, so losing an event here is fine (the
                // client resyncs from snapshots on reconnect).
                let _ = c.tx.try_send(text.clone());
            }
        }
    }

    pub fn send_conn(&self, user: &str, conn: u64, msg: &ServerMsg) {
        if let Some(c) = self
            .conns
            .get(user)
            .and_then(|l| l.iter().find(|c| c.id == conn))
        {
            let text: Arc<str> = serde_json::to_string(msg).expect("serialize").into();
            let _ = c.tx.try_send(text);
        }
    }

    fn event(&self, user: &str, e: Event) {
        self.send(user, &ServerMsg::event(e));
    }

    // ------------------------------------------------------------------ users

    pub async fn create_user(&mut self, name: &str) -> ApiResult<(Me, String)> {
        let key = new_account_key();
        let now = now_ms();
        let id = new_id("u_");
        for _ in 0..5 {
            let code = random_code(8);
            let res = sqlx::query(
                "INSERT INTO users (id, name, key_hash, friend_code, created_at, last_seen_at) VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(&id)
            .bind(name)
            .bind(hash_key(&key))
            .bind(&code)
            .bind(now)
            .bind(now)
            .execute(&self.db)
            .await;
            match res {
                Ok(_) => {
                    self.names.insert(id.clone(), name.to_string());
                    return Ok((
                        Me {
                            id,
                            name: name.to_string(),
                            friend_code: code,
                        },
                        key,
                    ));
                }
                Err(sqlx::Error::Database(e)) if e.is_unique_violation() => continue,
                Err(e) => return Err(e.into()),
            }
        }
        err(ErrorCode::Internal, "could not allocate a friend code")
    }

    pub async fn user_by_key(&mut self, key: &str) -> ApiResult<Option<Me>> {
        let row = sqlx::query("SELECT id, name, friend_code FROM users WHERE key_hash = ?")
            .bind(hash_key(key))
            .fetch_optional(&self.db)
            .await?;
        Ok(match row {
            Some(r) => {
                let me = Me {
                    id: r.try_get("id")?,
                    name: r.try_get("name")?,
                    friend_code: r.try_get("friend_code")?,
                };
                self.names.insert(me.id.clone(), me.name.clone());
                Some(me)
            }
            None => None,
        })
    }

    async fn me(&self, user: &str) -> ApiResult<Me> {
        let r = sqlx::query("SELECT id, name, friend_code FROM users WHERE id = ?")
            .bind(user)
            .fetch_one(&self.db)
            .await?;
        Ok(Me {
            id: r.try_get("id")?,
            name: r.try_get("name")?,
            friend_code: r.try_get("friend_code")?,
        })
    }

    async fn name_of(&mut self, user: &str) -> ApiResult<String> {
        if let Some(n) = self.names.get(user) {
            return Ok(n.clone());
        }
        let n: String = sqlx::query("SELECT name FROM users WHERE id = ?")
            .bind(user)
            .fetch_optional(&self.db)
            .await?
            .map(|r| r.get("name"))
            .unwrap_or_else(|| "?".into());
        self.names.insert(user.to_string(), n.clone());
        Ok(n)
    }

    async fn user_info(&mut self, user: &str) -> ApiResult<UserInfo> {
        Ok(UserInfo {
            id: user.to_string(),
            name: self.name_of(user).await?,
        })
    }

    async fn player_info(&mut self, user: &str) -> ApiResult<PlayerInfo> {
        Ok(PlayerInfo {
            id: user.to_string(),
            name: self.name_of(user).await?,
            online: self.is_online(user),
        })
    }

    pub async fn touch_user(&self, user: &str) {
        let _ = sqlx::query("UPDATE users SET last_seen_at = ? WHERE id = ?")
            .bind(now_ms())
            .bind(user)
            .execute(&self.db)
            .await;
    }

    /// Users who care about `user`'s presence: friends and opponents in active games.
    async fn presence_audience(&self, user: &str) -> ApiResult<HashSet<String>> {
        let mut out: HashSet<String> =
            sqlx::query("SELECT friend_id FROM friends WHERE user_id = ?")
                .bind(user)
                .fetch_all(&self.db)
                .await?
                .into_iter()
                .map(|r| r.get::<String, _>("friend_id"))
                .collect();
        for g in self.games.values() {
            if let Some(c) = g.row.color_of(user) {
                out.insert(g.row.player_id(c.opposite()).to_string());
            }
        }
        out.remove(user);
        Ok(out)
    }

    pub async fn broadcast_presence(&self, user: &str, online: bool) {
        match self.presence_audience(user).await {
            Ok(aud) => {
                let msg = ServerMsg::event(Event::Presence {
                    user_id: user.to_string(),
                    online,
                });
                for u in aud {
                    self.send(&u, &msg);
                }
            }
            Err(e) => tracing::warn!("presence: {}", e.message),
        }
    }

    /// Everything a freshly connected client needs.
    pub async fn initial_sync(&mut self, user: &str, conn: u64) -> ApiResult<()> {
        let rooms = self.my_rooms(user).await?;
        self.send_conn(user, conn, &ServerMsg::event(Event::MyRooms { rooms }));
        let games = self.active_summaries(user).await?;
        self.send_conn(user, conn, &ServerMsg::event(Event::ActiveGames { games }));
        let data = self.friends_data(user).await?;
        self.send_conn(user, conn, &ServerMsg::event(Event::Friends { data }));
        Ok(())
    }

    // ------------------------------------------------------------------ dispatch

    pub async fn handle(
        &mut self,
        user: &str,
        conn: u64,
        cmd: Command,
    ) -> ApiResult<Option<Reply>> {
        match cmd {
            Command::SetName { name } => {
                let Some(name) = clean_name(&name) else {
                    return err(ErrorCode::BadRequest, "invalid name");
                };
                sqlx::query("UPDATE users SET name = ? WHERE id = ?")
                    .bind(&name)
                    .bind(user)
                    .execute(&self.db)
                    .await?;
                self.names.insert(user.to_string(), name);
                Ok(Some(Reply::Me {
                    me: self.me(user).await?,
                }))
            }
            Command::RotateKey => {
                let key = new_account_key();
                sqlx::query("UPDATE users SET key_hash = ? WHERE id = ?")
                    .bind(hash_key(&key))
                    .bind(user)
                    .execute(&self.db)
                    .await?;
                Ok(Some(Reply::Key { key }))
            }
            Command::WatchLobby { on } => {
                if let Some(c) = self
                    .conns
                    .get_mut(user)
                    .and_then(|l| l.iter_mut().find(|c| c.id == conn))
                {
                    c.lobby = on;
                }
                if on {
                    let rooms = self.lobby_rooms().await?;
                    self.send_conn(user, conn, &ServerMsg::event(Event::Lobby { rooms }));
                }
                Ok(None)
            }
            Command::CreateRoom { settings } => self
                .create_room(user, settings, None)
                .await
                .map(|room| Some(Reply::Room { room })),
            Command::JoinRoom { room_id } => self
                .join_room(user, RoomKey::Id(room_id))
                .await
                .map(|game| Some(Reply::Game { game })),
            Command::JoinByCode { code } => self
                .join_room(user, RoomKey::Code(normalize_code(&code)))
                .await
                .map(|game| Some(Reply::Game { game })),
            Command::CancelRoom { room_id } => self.cancel_room(user, &room_id).await.map(|_| None),
            Command::DeclineInvite { room_id } => {
                self.decline_invite(user, &room_id).await.map(|_| None)
            }
            Command::GetGame { game_id } => self
                .get_game(user, &game_id)
                .await
                .map(|game| Some(Reply::Game { game })),
            Command::Move {
                game_id,
                ply,
                uci,
                cmd_id,
            } => self
                .make_move(user, &game_id, ply, &uci, &cmd_id)
                .await
                .map(|game| Some(Reply::Game { game })),
            Command::Resign { game_id } => self.game_action(user, &game_id, Action::Resign).await,
            Command::OfferDraw { game_id } => {
                self.game_action(user, &game_id, Action::OfferDraw).await
            }
            Command::AcceptDraw { game_id } => {
                self.game_action(user, &game_id, Action::AcceptDraw).await
            }
            Command::DeclineDraw { game_id } => {
                self.game_action(user, &game_id, Action::DeclineDraw).await
            }
            Command::ClaimDraw { game_id } => {
                self.game_action(user, &game_id, Action::ClaimDraw).await
            }
            Command::Rematch { game_id } => self.rematch(user, &game_id, true).await,
            Command::DeclineRematch { game_id } => self.rematch(user, &game_id, false).await,
            Command::History { before, limit } => {
                let games = self.history(user, before, limit.clamp(1, 50)).await?;
                Ok(Some(Reply::History { games }))
            }
            Command::Friends => Ok(Some(Reply::Friends {
                data: self.friends_data(user).await?,
            })),
            Command::AddFriend { code } => self
                .add_friend(user, &normalize_code(&code))
                .await
                .map(|_| None),
            Command::AddFriendUser { user_id } => {
                let played = sqlx::query(
                    "SELECT 1 FROM games WHERE (white_id = ? AND black_id = ?) OR (white_id = ? AND black_id = ?) LIMIT 1",
                )
                .bind(user)
                .bind(&user_id)
                .bind(&user_id)
                .bind(user)
                .fetch_optional(&self.db)
                .await?;
                if played.is_none() {
                    return err(ErrorCode::Forbidden, "you have not played with this user");
                }
                let code: String = sqlx::query("SELECT friend_code FROM users WHERE id = ?")
                    .bind(&user_id)
                    .fetch_one(&self.db)
                    .await?
                    .get("friend_code");
                self.add_friend(user, &code).await.map(|_| None)
            }
            Command::AcceptFriend { user_id } => {
                self.accept_friend(user, &user_id).await.map(|_| None)
            }
            Command::RemoveFriend { user_id } => {
                self.remove_friend(user, &user_id).await.map(|_| None)
            }
            Command::InviteFriend { user_id, settings } => {
                let fr = sqlx::query("SELECT 1 FROM friends WHERE user_id = ? AND friend_id = ?")
                    .bind(user)
                    .bind(&user_id)
                    .fetch_optional(&self.db)
                    .await?;
                if fr.is_none() {
                    return err(ErrorCode::Forbidden, "not a friend");
                }
                let settings = RoomSettings {
                    visibility: Visibility::Private,
                    ..settings
                };
                let room = self.create_room(user, settings, Some(&user_id)).await?;
                Ok(Some(Reply::Room { room }))
            }
        }
    }

    // ------------------------------------------------------------------ rooms

    async fn room_from_row(&mut self, r: &SqliteRow, viewer: Option<&str>) -> ApiResult<RoomInfo> {
        let creator: String = r.try_get("creator_id")?;
        let invitee: Option<String> = r.try_get("invitee_id")?;
        let initial: Option<i64> = r.try_get("initial_ms")?;
        let inc: Option<i64> = r.try_get("increment_ms")?;
        let vis: String = r.try_get("visibility")?;
        let color: String = r.try_get("color_pref")?;
        let show_code = viewer.is_some_and(|v| v == creator || Some(v) == invitee.as_deref());
        Ok(RoomInfo {
            id: r.try_get("id")?,
            code: if show_code {
                Some(r.try_get("code")?)
            } else {
                None
            },
            creator: self.user_info(&creator).await?,
            settings: RoomSettings {
                visibility: if vis == "public" {
                    Visibility::Public
                } else {
                    Visibility::Private
                },
                color: match color.as_str() {
                    "white" => ColorPref::White,
                    "black" => ColorPref::Black,
                    _ => ColorPref::Random,
                },
                time: initial.map(|i| TimeControl {
                    initial_ms: i as u64,
                    increment_ms: inc.unwrap_or(0) as u64,
                }),
            },
            invitee: match invitee {
                Some(i) => Some(self.user_info(&i).await?),
                None => None,
            },
            created_at: r.try_get("created_at")?,
        })
    }

    async fn lobby_rooms(&mut self) -> ApiResult<Vec<RoomInfo>> {
        let rows = sqlx::query(
            "SELECT * FROM rooms WHERE visibility = 'public' ORDER BY created_at DESC LIMIT ?",
        )
        .bind(LOBBY_LIMIT)
        .fetch_all(&self.db)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for r in &rows {
            out.push(self.room_from_row(r, None).await?);
        }
        Ok(out)
    }

    async fn my_rooms(&mut self, user: &str) -> ApiResult<Vec<RoomInfo>> {
        let rows = sqlx::query(
            "SELECT * FROM rooms WHERE creator_id = ? OR invitee_id = ? ORDER BY created_at DESC",
        )
        .bind(user)
        .bind(user)
        .fetch_all(&self.db)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for r in &rows {
            out.push(self.room_from_row(r, Some(user)).await?);
        }
        Ok(out)
    }

    async fn broadcast_lobby(&mut self) {
        let watchers: Vec<(String, u64)> = self
            .conns
            .iter()
            .flat_map(|(u, l)| l.iter().filter(|c| c.lobby).map(move |c| (u.clone(), c.id)))
            .collect();
        if watchers.is_empty() {
            return;
        }
        match self.lobby_rooms().await {
            Ok(rooms) => {
                let msg = ServerMsg::event(Event::Lobby { rooms });
                for (u, c) in watchers {
                    self.send_conn(&u, c, &msg);
                }
            }
            Err(e) => tracing::warn!("lobby broadcast: {}", e.message),
        }
    }

    async fn push_my_rooms(&mut self, user: &str) {
        if !self.is_online(user) {
            return;
        }
        if let Ok(rooms) = self.my_rooms(user).await {
            self.event(user, Event::MyRooms { rooms });
        }
    }

    async fn create_room(
        &mut self,
        user: &str,
        settings: RoomSettings,
        invitee: Option<&str>,
    ) -> ApiResult<RoomInfo> {
        if let Some(tc) = settings.time
            && !tc.is_valid()
        {
            return err(ErrorCode::BadRequest, "invalid time control");
        }
        let open: i64 = sqlx::query("SELECT COUNT(*) AS n FROM rooms WHERE creator_id = ?")
            .bind(user)
            .fetch_one(&self.db)
            .await?
            .get("n");
        if open >= MAX_OPEN_ROOMS_PER_USER {
            return err(ErrorCode::Conflict, "too many open rooms");
        }
        let id = new_id("r_");
        let now = now_ms();
        let mut code = random_code(8);
        for attempt in 0..5 {
            let res = sqlx::query(
                "INSERT INTO rooms (id, code, creator_id, visibility, color_pref, initial_ms, increment_ms, invitee_id, created_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&id)
            .bind(&code)
            .bind(user)
            .bind(match settings.visibility {
                Visibility::Public => "public",
                Visibility::Private => "private",
            })
            .bind(match settings.color {
                ColorPref::White => "white",
                ColorPref::Black => "black",
                ColorPref::Random => "random",
            })
            .bind(settings.time.map(|t| t.initial_ms as i64))
            .bind(settings.time.map(|t| t.increment_ms as i64))
            .bind(invitee)
            .bind(now)
            .execute(&self.db)
            .await;
            match res {
                Ok(_) => break,
                Err(sqlx::Error::Database(e)) if e.is_unique_violation() && attempt < 4 => {
                    code = random_code(8)
                }
                Err(e) => return Err(e.into()),
            }
        }
        let room = RoomInfo {
            id,
            code: Some(code),
            creator: self.user_info(user).await?,
            settings,
            invitee: match invitee {
                Some(i) => Some(self.user_info(i).await?),
                None => None,
            },
            created_at: now,
        };
        self.push_my_rooms(user).await;
        if let Some(i) = invitee {
            self.event(i, Event::Invited { room: room.clone() });
            self.push_my_rooms(i).await;
        }
        if settings.visibility == Visibility::Public {
            self.broadcast_lobby().await;
        }
        Ok(room)
    }

    async fn cancel_room(&mut self, user: &str, room_id: &str) -> ApiResult<()> {
        let r = sqlx::query("SELECT creator_id, invitee_id, visibility FROM rooms WHERE id = ?")
            .bind(room_id)
            .fetch_optional(&self.db)
            .await?;
        let Some(r) = r else {
            return err(ErrorCode::NotFound, "room not found");
        };
        let creator: String = r.get("creator_id");
        if creator != user {
            return err(ErrorCode::Forbidden, "not your room");
        }
        let invitee: Option<String> = r.get("invitee_id");
        let public = r.get::<String, _>("visibility") == "public";
        sqlx::query("DELETE FROM rooms WHERE id = ?")
            .bind(room_id)
            .execute(&self.db)
            .await?;
        self.push_my_rooms(user).await;
        if let Some(i) = invitee {
            self.push_my_rooms(&i).await;
        }
        if public {
            self.broadcast_lobby().await;
        }
        Ok(())
    }

    async fn decline_invite(&mut self, user: &str, room_id: &str) -> ApiResult<()> {
        let r = sqlx::query("SELECT creator_id FROM rooms WHERE id = ? AND invitee_id = ?")
            .bind(room_id)
            .bind(user)
            .fetch_optional(&self.db)
            .await?;
        let Some(r) = r else {
            return err(ErrorCode::NotFound, "invite not found");
        };
        let creator: String = r.get("creator_id");
        sqlx::query("DELETE FROM rooms WHERE id = ?")
            .bind(room_id)
            .execute(&self.db)
            .await?;
        let by = self.user_info(user).await?;
        self.event(
            &creator,
            Event::InviteDeclined {
                room_id: room_id.to_string(),
                by,
            },
        );
        self.push_my_rooms(&creator).await;
        self.push_my_rooms(user).await;
        Ok(())
    }

    async fn join_room(&mut self, user: &str, key: RoomKey) -> ApiResult<GameState> {
        let row = match &key {
            RoomKey::Id(id) => {
                sqlx::query("SELECT * FROM rooms WHERE id = ?")
                    .bind(id)
                    .fetch_optional(&self.db)
                    .await?
            }
            RoomKey::Code(code) => {
                sqlx::query("SELECT * FROM rooms WHERE code = ?")
                    .bind(code)
                    .fetch_optional(&self.db)
                    .await?
            }
        };
        let Some(row) = row else {
            return err(ErrorCode::NotFound, "room not found");
        };
        let room = self.room_from_row(&row, None).await?;
        let invitee: Option<String> = row.try_get("invitee_id")?;
        if room.creator.id == user {
            return err(ErrorCode::Conflict, "this is your own room");
        }
        let allowed = match &key {
            RoomKey::Code(_) => invitee.is_none() || invitee.as_deref() == Some(user),
            RoomKey::Id(_) => {
                (room.settings.visibility == Visibility::Public && invitee.is_none())
                    || invitee.as_deref() == Some(user)
            }
        };
        if !allowed {
            // Do not reveal that a private room exists.
            return err(ErrorCode::NotFound, "room not found");
        }
        if self.active_count(user) >= MAX_ACTIVE_GAMES_PER_USER {
            return err(ErrorCode::Conflict, "too many active games");
        }
        let creator_white = match room.settings.color {
            ColorPref::White => true,
            ColorPref::Black => false,
            ColorPref::Random => rand::random::<bool>(),
        };
        let (white, black) = if creator_white {
            (room.creator.id.clone(), user.to_string())
        } else {
            (user.to_string(), room.creator.id.clone())
        };
        let now = now_ms();
        let row = new_game_row(white, black, room.settings.time, now);
        let mut tx = self.db.begin().await?;
        let deleted = sqlx::query("DELETE FROM rooms WHERE id = ?")
            .bind(&room.id)
            .execute(&mut *tx)
            .await?;
        if deleted.rows_affected() != 1 {
            return err(ErrorCode::NotFound, "room not found");
        }
        insert_game(&mut tx, &row).await?;
        tx.commit().await?;
        let lg = LiveGame {
            row,
            game: Game::new(),
            cmd_ids: HashMap::new(),
            last_draw_offer: [None, None],
        };
        let gid = lg.row.id.clone();
        self.games.insert(gid.clone(), lg);
        let opponent = self.user_info(user).await?;
        self.event(
            &room.creator.id,
            Event::RoomJoined {
                room_id: room.id.clone(),
                game_id: gid.clone(),
                opponent,
            },
        );
        self.after_game_change(&gid, true).await?;
        self.push_my_rooms(&room.creator.id).await;
        if let Some(i) = invitee {
            self.push_my_rooms(&i).await;
        }
        if room.settings.visibility == Visibility::Public {
            self.broadcast_lobby().await;
        }
        self.snapshot(&gid).await
    }

    fn active_count(&self, user: &str) -> usize {
        self.games
            .values()
            .filter(|g| g.row.color_of(user).is_some())
            .count()
    }

    // ------------------------------------------------------------------ games

    async fn snapshot_of(&mut self, lg: &LiveGame) -> ApiResult<GameState> {
        let now = now_ms();
        Ok(GameState {
            id: lg.row.id.clone(),
            white: self.player_info(&lg.row.white_id).await?,
            black: self.player_info(&lg.row.black_id).await?,
            time: lg.row.tc,
            moves: lg.game.moves().iter().map(|m| m.uci.clone()).collect(),
            status: lg.row.status,
            result: lg.row.result,
            reason: lg.row.reason,
            draw_offer: lg.row.draw_offer,
            rematch_offer: lg.row.rematch_offer,
            rematch_game: lg.row.rematch_game_id.clone(),
            clock: lg.clock(now),
            version: lg.row.version as u64,
            created_at: lg.row.created_at,
            updated_at: lg.row.updated_at,
            ended_at: lg.row.ended_at,
        })
    }

    async fn snapshot(&mut self, game_id: &str) -> ApiResult<GameState> {
        let lg = self.load_game(game_id).await?;
        self.snapshot_of(&lg).await
    }

    /// Active game from memory, or a finished one from the database.
    async fn load_game(&self, game_id: &str) -> ApiResult<LiveGame> {
        if let Some(g) = self.games.get(game_id) {
            return Ok(g.clone());
        }
        let r = sqlx::query("SELECT * FROM games WHERE id = ?")
            .bind(game_id)
            .fetch_optional(&self.db)
            .await?;
        let Some(r) = r else {
            return err(ErrorCode::NotFound, "game not found");
        };
        let row = row_to_game(&r)?;
        self.load_moves(row).await.map_err(|e| {
            tracing::error!("{e}");
            ApiError::new(ErrorCode::Internal, "corrupt game")
        })
    }

    async fn get_game(&mut self, user: &str, game_id: &str) -> ApiResult<GameState> {
        let lg = self.load_game(game_id).await?;
        if lg.row.color_of(user).is_none() {
            return err(ErrorCode::NotFound, "game not found");
        }
        self.snapshot_of(&lg).await
    }

    /// Persists `lg` (game row + optional new move) atomically, then installs it.
    async fn commit(
        &mut self,
        lg: LiveGame,
        new_move: Option<(&str, &str, &str)>,
    ) -> ApiResult<()> {
        let mut tx = self.db.begin().await?;
        if let Some((uci, san, cmd_id)) = new_move {
            sqlx::query("INSERT INTO moves (game_id, ply, uci, san, cmd_id, played_at) VALUES (?, ?, ?, ?, ?, ?)")
                .bind(&lg.row.id)
                .bind(lg.game.ply() as i64 - 1)
                .bind(uci)
                .bind(san)
                .bind(cmd_id)
                .bind(lg.row.updated_at)
                .execute(&mut *tx)
                .await?;
        }
        update_game(&mut tx, &lg.row).await?;
        tx.commit().await?;
        let finished = lg.row.status == GameStatus::Finished;
        let id = lg.row.id.clone();
        if finished {
            self.games.remove(&id);
        } else {
            self.games.insert(id, lg);
        }
        Ok(())
    }

    /// Pushes the snapshot to both players and refreshes their active-game lists.
    async fn after_game_change_with(&mut self, lg: &LiveGame, lists: bool) -> ApiResult<()> {
        let snap = self.snapshot_of(lg).await?;
        let msg = ServerMsg::event(Event::Game { game: snap });
        for u in [&lg.row.white_id, &lg.row.black_id] {
            self.send(u, &msg);
        }
        if lists {
            for u in [lg.row.white_id.clone(), lg.row.black_id.clone()] {
                if self.is_online(&u) {
                    let games = self.active_summaries(&u).await?;
                    self.event(&u, Event::ActiveGames { games });
                }
            }
        }
        Ok(())
    }

    async fn after_game_change(&mut self, game_id: &str, lists: bool) -> ApiResult<()> {
        let lg = self.load_game(game_id).await?;
        self.after_game_change_with(&lg, lists).await
    }

    async fn make_move(
        &mut self,
        user: &str,
        game_id: &str,
        ply: u32,
        uci: &str,
        cmd_id: &str,
    ) -> ApiResult<GameState> {
        if cmd_id.is_empty() || cmd_id.len() > 64 || uci.len() > 5 {
            return err(ErrorCode::BadRequest, "bad move request");
        }
        let mut lg = self.load_game(game_id).await?;
        let Some(color) = lg.row.color_of(user) else {
            return err(ErrorCode::NotFound, "game not found");
        };
        // Idempotency: the same command again returns the current state.
        if lg.cmd_ids.contains_key(cmd_id) {
            return self.snapshot_of(&lg).await;
        }
        if lg.row.status != GameStatus::Active {
            // A finished game may still have this cmd_id in the DB (e.g. the move that mated).
            let seen = sqlx::query("SELECT 1 FROM moves WHERE game_id = ? AND cmd_id = ?")
                .bind(game_id)
                .bind(cmd_id)
                .fetch_optional(&self.db)
                .await?;
            if seen.is_some() {
                return self.snapshot_of(&lg).await;
            }
            return err(ErrorCode::GameOver, "the game is over");
        }
        let now = now_ms();
        if lg.check_flag(now) {
            self.commit(lg.clone(), None).await?;
            self.after_game_change_with(&lg, true).await?;
            return err(ErrorCode::GameOver, "time is up");
        }
        if lg.game.side_to_move() != color {
            return err(ErrorCode::NotYourTurn, "not your turn");
        }
        if ply as usize != lg.game.ply() {
            let snap = self.snapshot_of(&lg).await?;
            self.send(user, &ServerMsg::event(Event::Game { game: snap }));
            return err(ErrorCode::Stale, "the game has changed");
        }
        // Clock: charge the mover, add increment.
        if lg.row.tc.is_some()
            && let Some(ts) = lg.row.turn_started_at
        {
            let left = lg.row.ms(color).unwrap_or(0) - (now - ts);
            let inc = lg.row.tc.map(|t| t.increment_ms as i64).unwrap_or(0);
            *lg.row.ms_mut(color) = Some(left.max(0) + inc);
        }
        let played = match lg.game.play_uci(uci) {
            Ok(m) => m,
            Err(chess_core::MoveError::Malformed) => {
                return err(ErrorCode::BadRequest, "malformed move");
            }
            Err(chess_core::MoveError::GameOver) => {
                return err(ErrorCode::GameOver, "the game is over");
            }
            Err(chess_core::MoveError::Illegal) => {
                return err(ErrorCode::IllegalMove, "illegal move");
            }
        };
        lg.cmd_ids.insert(cmd_id.to_string(), lg.game.ply() - 1);
        if lg.row.tc.is_some() {
            lg.row.turn_started_at = if lg.game.ply() >= 2 { Some(now) } else { None };
        }
        // Moving declines a draw offered to the mover.
        if lg.row.draw_offer == Some(color.opposite()) {
            lg.row.draw_offer = None;
        }
        lg.touch(now);
        if let Some(o) = lg.game.outcome() {
            lg.finish(o.result, o.reason, now);
        }
        let ended = lg.row.status == GameStatus::Finished;
        self.commit(lg.clone(), Some((&played.uci, &played.san, cmd_id)))
            .await?;
        self.after_game_change_with(&lg, true).await?;
        if ended {
            tracing::info!(game = game_id, "game finished: {:?}", lg.row.reason);
        }
        self.snapshot_of(&lg).await
    }

    async fn game_action(
        &mut self,
        user: &str,
        game_id: &str,
        action: Action,
    ) -> ApiResult<Option<Reply>> {
        let mut lg = self.load_game(game_id).await?;
        let Some(color) = lg.row.color_of(user) else {
            return err(ErrorCode::NotFound, "game not found");
        };
        if lg.row.status != GameStatus::Active {
            return err(ErrorCode::GameOver, "the game is over");
        }
        let now = now_ms();
        if lg.check_flag(now) {
            self.commit(lg.clone(), None).await?;
            self.after_game_change_with(&lg, true).await?;
            return err(ErrorCode::GameOver, "time is up");
        }
        match action {
            Action::Resign => lg.finish(
                GameResult::win_for(color.opposite()),
                EndReason::Resignation,
                now,
            ),
            Action::OfferDraw => {
                if lg.row.draw_offer == Some(color.opposite()) {
                    lg.finish(GameResult::Draw, EndReason::Agreement, now);
                } else if lg.row.draw_offer == Some(color) {
                    return Ok(None);
                } else {
                    let ply = lg.game.ply();
                    if lg.last_draw_offer[color_idx(color)] == Some(ply) {
                        return err(ErrorCode::RateLimited, "draw already offered at this move");
                    }
                    lg.last_draw_offer[color_idx(color)] = Some(ply);
                    lg.row.draw_offer = Some(color);
                    lg.touch(now);
                }
            }
            Action::AcceptDraw => {
                if lg.row.draw_offer != Some(color.opposite()) {
                    return err(ErrorCode::Conflict, "no draw offer");
                }
                lg.finish(GameResult::Draw, EndReason::Agreement, now);
            }
            Action::DeclineDraw => {
                if lg.row.draw_offer != Some(color.opposite()) {
                    return Ok(None);
                }
                lg.row.draw_offer = None;
                lg.touch(now);
            }
            Action::ClaimDraw => {
                let Some(reason) = lg.game.claimable_draw() else {
                    return err(ErrorCode::Conflict, "no draw to claim");
                };
                lg.finish(GameResult::Draw, reason, now);
            }
        }
        let finished = lg.row.status == GameStatus::Finished;
        self.commit(lg.clone(), None).await?;
        self.after_game_change_with(&lg, finished).await?;
        Ok(Some(Reply::Game {
            game: self.snapshot_of(&lg).await?,
        }))
    }

    async fn rematch(
        &mut self,
        user: &str,
        game_id: &str,
        offer: bool,
    ) -> ApiResult<Option<Reply>> {
        let mut lg = self.load_game(game_id).await?;
        let Some(color) = lg.row.color_of(user) else {
            return err(ErrorCode::NotFound, "game not found");
        };
        if lg.row.status != GameStatus::Finished {
            return err(ErrorCode::Conflict, "the game is not over");
        }
        if lg.row.rematch_game_id.is_some() {
            return err(ErrorCode::Conflict, "rematch already started");
        }
        let now = now_ms();
        if !offer {
            if lg.row.rematch_offer.is_none() {
                return Ok(None);
            }
            lg.row.rematch_offer = None;
            lg.touch(now);
            self.commit(lg.clone(), None).await?;
            self.after_game_change_with(&lg, false).await?;
            return Ok(None);
        }
        if lg.row.rematch_offer == Some(color) {
            return Ok(None);
        }
        if lg.row.rematch_offer == Some(color.opposite()) {
            // Accept: new game with colours swapped.
            if self.active_count(user) >= MAX_ACTIVE_GAMES_PER_USER {
                return err(ErrorCode::Conflict, "too many active games");
            }
            let new_row = new_game_row(
                lg.row.black_id.clone(),
                lg.row.white_id.clone(),
                lg.row.tc,
                now,
            );
            lg.row.rematch_offer = None;
            lg.row.rematch_game_id = Some(new_row.id.clone());
            lg.touch(now);
            let mut tx = self.db.begin().await?;
            insert_game(&mut tx, &new_row).await?;
            update_game(&mut tx, &lg.row).await?;
            tx.commit().await?;
            let new_id = new_row.id.clone();
            self.games.insert(
                new_id.clone(),
                LiveGame {
                    row: new_row,
                    game: Game::new(),
                    cmd_ids: HashMap::new(),
                    last_draw_offer: [None, None],
                },
            );
            self.after_game_change_with(&lg, false).await?;
            self.after_game_change(&new_id, true).await?;
            return Ok(Some(Reply::Game {
                game: self.snapshot(&new_id).await?,
            }));
        }
        lg.row.rematch_offer = Some(color);
        lg.touch(now);
        self.commit(lg.clone(), None).await?;
        self.after_game_change_with(&lg, false).await?;
        Ok(None)
    }

    /// Ends games whose running clock reached zero. Called periodically.
    pub async fn sweep_clocks(&mut self) {
        let now = now_ms();
        let flagged: Vec<String> = self
            .games
            .values()
            .filter(|g| g.running().is_some_and(|c| g.remaining(c, now) == Some(0)))
            .map(|g| g.row.id.clone())
            .collect();
        for id in flagged {
            let Some(mut lg) = self.games.get(&id).cloned() else {
                continue;
            };
            if lg.check_flag(now) {
                if let Err(e) = self.commit(lg.clone(), None).await {
                    tracing::error!("flag commit failed: {}", e.message);
                    continue;
                }
                tracing::info!(game = id, "flag fell");
                let _ = self.after_game_change_with(&lg, true).await;
            }
        }
    }

    async fn summary_of(&mut self, lg: &LiveGame) -> ApiResult<GameSummary> {
        Ok(GameSummary {
            id: lg.row.id.clone(),
            white: self.player_info(&lg.row.white_id).await?,
            black: self.player_info(&lg.row.black_id).await?,
            time: lg.row.tc,
            ply: lg.game.ply() as u32,
            status: lg.row.status,
            result: lg.row.result,
            reason: lg.row.reason,
            last_move: lg.game.moves().last().map(|m| m.uci.clone()),
            fen: lg.game.fen(),
            updated_at: lg.row.updated_at,
            ended_at: lg.row.ended_at,
        })
    }

    async fn active_summaries(&mut self, user: &str) -> ApiResult<Vec<GameSummary>> {
        let mut mine: Vec<LiveGame> = self
            .games
            .values()
            .filter(|g| g.row.color_of(user).is_some())
            .cloned()
            .collect();
        mine.sort_by_key(|g| std::cmp::Reverse(g.row.updated_at));
        let mut out = Vec::with_capacity(mine.len());
        for g in &mine {
            out.push(self.summary_of(g).await?);
        }
        Ok(out)
    }

    async fn history(
        &mut self,
        user: &str,
        before: Option<i64>,
        limit: u32,
    ) -> ApiResult<Vec<GameSummary>> {
        let rows = sqlx::query(
            "SELECT * FROM games WHERE status = 'finished' AND (white_id = ? OR black_id = ?) AND ended_at < ?
             ORDER BY ended_at DESC LIMIT ?",
        )
        .bind(user)
        .bind(user)
        .bind(before.unwrap_or(i64::MAX))
        .bind(limit as i64)
        .fetch_all(&self.db)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for r in &rows {
            let row = row_to_game(r)?;
            let lg = self.load_moves(row).await.map_err(|e| {
                tracing::error!("{e}");
                ApiError::new(ErrorCode::Internal, "corrupt game")
            })?;
            out.push(self.summary_of(&lg).await?);
        }
        Ok(out)
    }

    // ------------------------------------------------------------------ friends

    async fn friends_data(&mut self, user: &str) -> ApiResult<FriendsData> {
        let mut friends = Vec::new();
        let rows =
            sqlx::query("SELECT friend_id FROM friends WHERE user_id = ? ORDER BY created_at")
                .bind(user)
                .fetch_all(&self.db)
                .await?;
        for r in rows {
            let id: String = r.get("friend_id");
            friends.push(FriendInfo {
                online: self.is_online(&id),
                user: self.user_info(&id).await?,
                state: FriendState::Friend,
            });
        }
        let rows = sqlx::query("SELECT from_id, to_id FROM friend_requests WHERE from_id = ? OR to_id = ? ORDER BY created_at")
            .bind(user)
            .bind(user)
            .fetch_all(&self.db)
            .await?;
        for r in rows {
            let from: String = r.get("from_id");
            let to: String = r.get("to_id");
            let (other, state) = if from == user {
                (to, FriendState::Outgoing)
            } else {
                (from, FriendState::Incoming)
            };
            friends.push(FriendInfo {
                online: false,
                user: self.user_info(&other).await?,
                state,
            });
        }
        let rows = sqlx::query(
            "SELECT CASE WHEN white_id = ? THEN black_id ELSE white_id END AS opp, MAX(updated_at) AS t
             FROM games WHERE white_id = ? OR black_id = ? GROUP BY opp ORDER BY t DESC LIMIT 10",
        )
        .bind(user)
        .bind(user)
        .bind(user)
        .fetch_all(&self.db)
        .await?;
        let mut recent = Vec::new();
        for r in rows {
            let id: String = r.get("opp");
            recent.push(self.user_info(&id).await?);
        }
        Ok(FriendsData { friends, recent })
    }

    async fn push_friends(&mut self, user: &str) {
        if !self.is_online(user) {
            return;
        }
        if let Ok(data) = self.friends_data(user).await {
            self.event(user, Event::Friends { data });
        }
    }

    async fn add_friend(&mut self, user: &str, code: &str) -> ApiResult<()> {
        let r = sqlx::query("SELECT id FROM users WHERE friend_code = ?")
            .bind(code)
            .fetch_optional(&self.db)
            .await?;
        let Some(r) = r else {
            return err(ErrorCode::NotFound, "no user with this code");
        };
        let other: String = r.get("id");
        if other == user {
            return err(ErrorCode::BadRequest, "that is your own code");
        }
        let already = sqlx::query("SELECT 1 FROM friends WHERE user_id = ? AND friend_id = ?")
            .bind(user)
            .bind(&other)
            .fetch_optional(&self.db)
            .await?;
        if already.is_some() {
            return err(ErrorCode::Conflict, "already friends");
        }
        let reverse = sqlx::query("SELECT 1 FROM friend_requests WHERE from_id = ? AND to_id = ?")
            .bind(&other)
            .bind(user)
            .fetch_optional(&self.db)
            .await?;
        if reverse.is_some() {
            return self.accept_friend(user, &other).await;
        }
        let pending: i64 =
            sqlx::query("SELECT COUNT(*) AS n FROM friend_requests WHERE from_id = ?")
                .bind(user)
                .fetch_one(&self.db)
                .await?
                .get("n");
        if pending >= 50 {
            return err(ErrorCode::RateLimited, "too many pending requests");
        }
        sqlx::query(
            "INSERT OR IGNORE INTO friend_requests (from_id, to_id, created_at) VALUES (?, ?, ?)",
        )
        .bind(user)
        .bind(&other)
        .bind(now_ms())
        .execute(&self.db)
        .await?;
        let from = self.user_info(user).await?;
        self.event(&other, Event::FriendRequest { from });
        self.push_friends(user).await;
        self.push_friends(&other).await;
        Ok(())
    }

    async fn accept_friend(&mut self, user: &str, other: &str) -> ApiResult<()> {
        let mut tx = self.db.begin().await?;
        let del = sqlx::query("DELETE FROM friend_requests WHERE from_id = ? AND to_id = ?")
            .bind(other)
            .bind(user)
            .execute(&mut *tx)
            .await?;
        if del.rows_affected() == 0 {
            return err(ErrorCode::NotFound, "no friend request");
        }
        sqlx::query("DELETE FROM friend_requests WHERE from_id = ? AND to_id = ?")
            .bind(user)
            .bind(other)
            .execute(&mut *tx)
            .await?;
        let now = now_ms();
        for (a, b) in [(user, other), (other, user)] {
            sqlx::query(
                "INSERT OR IGNORE INTO friends (user_id, friend_id, created_at) VALUES (?, ?, ?)",
            )
            .bind(a)
            .bind(b)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        self.push_friends(user).await;
        self.push_friends(other).await;
        Ok(())
    }

    async fn remove_friend(&mut self, user: &str, other: &str) -> ApiResult<()> {
        let mut tx = self.db.begin().await?;
        sqlx::query("DELETE FROM friends WHERE (user_id = ? AND friend_id = ?) OR (user_id = ? AND friend_id = ?)")
            .bind(user)
            .bind(other)
            .bind(other)
            .bind(user)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM friend_requests WHERE (from_id = ? AND to_id = ?) OR (from_id = ? AND to_id = ?)")
            .bind(user)
            .bind(other)
            .bind(other)
            .bind(user)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.push_friends(user).await;
        self.push_friends(other).await;
        Ok(())
    }
}

enum RoomKey {
    Id(String),
    Code(String),
}

#[derive(Clone, Copy)]
enum Action {
    Resign,
    OfferDraw,
    AcceptDraw,
    DeclineDraw,
    ClaimDraw,
}

fn new_game_row(white: String, black: String, tc: Option<TimeControl>, now: i64) -> GameRow {
    GameRow {
        id: new_id("g_"),
        white_id: white,
        black_id: black,
        tc,
        status: GameStatus::Active,
        result: None,
        reason: None,
        white_ms: tc.map(|t| t.initial_ms as i64),
        black_ms: tc.map(|t| t.initial_ms as i64),
        turn_started_at: None,
        draw_offer: None,
        rematch_offer: None,
        rematch_game_id: None,
        version: 1,
        created_at: now,
        updated_at: now,
        ended_at: None,
    }
}
