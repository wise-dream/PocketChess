//! Wire protocol between the Pocket Chess client and server.
//!
//! One WebSocket connection per client. Every frame is a JSON text message.
//! The client first sends [`ClientMsg::Hello`]; the server answers with
//! [`ServerMsg::Welcome`] (or [`ServerMsg::Fatal`]). After that the client sends
//! requests ([`ClientMsg::Req`]) correlated by a client-chosen `id`, and the server
//! pushes [`Event`]s at any time.
//!
//! Game state is always sent as a full [`GameState`] snapshot carrying a monotonically
//! increasing `version`; clients keep the snapshot with the highest version, so
//! duplicated or reordered events are harmless.

use serde::{Deserialize, Serialize};

pub use chess_core::{Color, EndReason, GameResult};

/// Bumped on incompatible changes.
pub const PROTOCOL_VERSION: u32 = 1;
/// Maximum accepted size of one client frame, in bytes.
pub const MAX_FRAME_BYTES: usize = 16 * 1024;
pub const NAME_MAX_CHARS: usize = 24;

pub type UserId = String;
pub type GameId = String;
pub type RoomId = String;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    Hello {
        protocol: u32,
        /// Secret account key. `None` creates a new account.
        key: Option<String>,
        /// Display name, used when creating an account.
        name: Option<String>,
        client_version: String,
    },
    Req {
        id: u64,
        cmd: Command,
    },
    Ping,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    SetName {
        name: String,
    },
    /// Replace the account key; the old key stops working.
    RotateKey,
    /// Start/stop receiving [`Event::Lobby`] updates.
    WatchLobby {
        on: bool,
    },
    CreateRoom {
        settings: RoomSettings,
    },
    /// Join a public room by id, or any room the user was invited to.
    JoinRoom {
        room_id: RoomId,
    },
    /// Join a room (public or private) by its invite code.
    JoinByCode {
        code: String,
    },
    CancelRoom {
        room_id: RoomId,
    },
    /// Full snapshot of a game the user plays in (or finished game for replay).
    GetGame {
        game_id: GameId,
    },
    /// Make a move. `ply` is the number of moves the client has seen; the move is
    /// rejected with [`ErrorCode::Stale`] if the game has moved on. `cmd_id` makes
    /// the request idempotent: re-sending the same `cmd_id` returns the original result.
    Move {
        game_id: GameId,
        ply: u32,
        uci: String,
        cmd_id: String,
    },
    Resign {
        game_id: GameId,
    },
    OfferDraw {
        game_id: GameId,
    },
    /// Accept a pending draw offer from the opponent.
    AcceptDraw {
        game_id: GameId,
    },
    DeclineDraw {
        game_id: GameId,
    },
    /// Claim a draw by threefold repetition or the 50-move rule.
    ClaimDraw {
        game_id: GameId,
    },
    /// Offer (or accept, if the opponent already offered) a rematch.
    Rematch {
        game_id: GameId,
    },
    DeclineRematch {
        game_id: GameId,
    },
    /// Finished games, newest first. `before` is an `ended_at` cursor (ms).
    History {
        before: Option<i64>,
        limit: u32,
    },
    Friends,
    AddFriend {
        code: String,
    },
    /// Send a friend request to someone you have played with.
    AddFriendUser {
        user_id: UserId,
    },
    AcceptFriend {
        user_id: UserId,
    },
    /// Removes a friend, cancels an outgoing request or declines an incoming one.
    RemoveFriend {
        user_id: UserId,
    },
    /// Creates a private room reserved for the friend and notifies them.
    InviteFriend {
        user_id: UserId,
        settings: RoomSettings,
    },
    DeclineInvite {
        room_id: RoomId,
    },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    Public,
    Private,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ColorPref {
    White,
    Black,
    Random,
}

/// Clock settings. `None` everywhere means a correspondence-style game without clocks.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TimeControl {
    pub initial_ms: u64,
    pub increment_ms: u64,
}

impl TimeControl {
    pub const MIN_INITIAL_MS: u64 = 30_000;
    pub const MAX_INITIAL_MS: u64 = 180 * 60_000;
    pub const MAX_INCREMENT_MS: u64 = 180_000;

    pub fn minutes(m: u64, inc_s: u64) -> TimeControl {
        TimeControl {
            initial_ms: m * 60_000,
            increment_ms: inc_s * 1000,
        }
    }
    pub fn is_valid(&self) -> bool {
        (Self::MIN_INITIAL_MS..=Self::MAX_INITIAL_MS).contains(&self.initial_ms)
            && self.increment_ms <= Self::MAX_INCREMENT_MS
    }
    /// e.g. "5+3", "10+0", "1.5+0"
    pub fn label(&self) -> String {
        let m = self.initial_ms as f64 / 60_000.0;
        let ms = if (m - m.round()).abs() < 1e-9 {
            format!("{}", m.round() as u64)
        } else {
            format!("{m:.1}")
        };
        format!("{ms}+{}", self.increment_ms / 1000)
    }
    /// PGN TimeControl tag, e.g. "300+3".
    pub fn pgn(&self) -> String {
        format!("{}+{}", self.initial_ms / 1000, self.increment_ms / 1000)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoomSettings {
    pub visibility: Visibility,
    pub color: ColorPref,
    pub time: Option<TimeControl>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserInfo {
    pub id: UserId,
    pub name: String,
}

/// The connected user's own profile.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Me {
    pub id: UserId,
    pub name: String,
    /// Short public code other people use to add this user as a friend.
    pub friend_code: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoomInfo {
    pub id: RoomId,
    /// Invite code. Present only for the creator (and the invited friend).
    pub code: Option<String>,
    pub creator: UserInfo,
    pub settings: RoomSettings,
    /// Friend this room is reserved for, if any.
    pub invitee: Option<UserInfo>,
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerInfo {
    pub id: UserId,
    pub name: String,
    pub online: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClockState {
    pub white_ms: u64,
    pub black_ms: u64,
    /// Side whose clock is running (None before both sides moved, or after the end).
    pub running: Option<Color>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GameStatus {
    Active,
    Finished,
}

/// Full authoritative game snapshot.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct GameState {
    pub id: GameId,
    pub white: PlayerInfo,
    pub black: PlayerInfo,
    pub time: Option<TimeControl>,
    /// All moves in standard UCI notation.
    pub moves: Vec<String>,
    pub status: GameStatus,
    pub result: Option<GameResult>,
    pub reason: Option<EndReason>,
    /// Colour of the player who offers a draw, if any.
    pub draw_offer: Option<Color>,
    /// Colour of the player who offers a rematch, if any.
    pub rematch_offer: Option<Color>,
    /// Game created by an accepted rematch.
    pub rematch_game: Option<GameId>,
    pub clock: Option<ClockState>,
    /// Increases with every change of this game.
    pub version: u64,
    pub created_at: i64,
    pub updated_at: i64,
    pub ended_at: Option<i64>,
}

impl GameState {
    pub fn color_of(&self, user: &str) -> Option<Color> {
        if self.white.id == user {
            Some(Color::White)
        } else if self.black.id == user {
            Some(Color::Black)
        } else {
            None
        }
    }
    pub fn player(&self, c: Color) -> &PlayerInfo {
        match c {
            Color::White => &self.white,
            Color::Black => &self.black,
        }
    }
    pub fn side_to_move(&self) -> Color {
        if self.moves.len().is_multiple_of(2) {
            Color::White
        } else {
            Color::Black
        }
    }
}

/// Short entry for lists (active games, history).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct GameSummary {
    pub id: GameId,
    pub white: PlayerInfo,
    pub black: PlayerInfo,
    pub time: Option<TimeControl>,
    pub ply: u32,
    pub status: GameStatus,
    pub result: Option<GameResult>,
    pub reason: Option<EndReason>,
    pub last_move: Option<String>,
    pub fen: String,
    pub updated_at: i64,
    pub ended_at: Option<i64>,
}

impl GameSummary {
    pub fn side_to_move(&self) -> Color {
        if self.ply.is_multiple_of(2) {
            Color::White
        } else {
            Color::Black
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FriendState {
    Friend,
    /// I sent a request.
    Outgoing,
    /// They sent me a request.
    Incoming,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct FriendInfo {
    pub user: UserInfo,
    pub online: bool,
    pub state: FriendState,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FriendsData {
    pub friends: Vec<FriendInfo>,
    pub recent: Vec<UserInfo>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMsg {
    Welcome {
        me: Me,
        /// The account key: returned when an account is created.
        new_key: Option<String>,
        server_version: String,
        /// Server wall clock (ms since UNIX epoch).
        server_time: i64,
    },
    /// Unrecoverable problem with the session (bad key, unsupported protocol...).
    Fatal {
        code: ErrorCode,
        message: String,
    },
    Resp {
        id: u64,
        #[serde(flatten)]
        result: Response,
    },
    Event {
        #[serde(flatten)]
        event: Event,
    },
    Pong,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)] // short-lived, one per reply
pub enum Response {
    Ok {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data: Option<Reply>,
    },
    Err {
        code: ErrorCode,
        message: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Reply {
    Me { me: Me },
    Key { key: String },
    Room { room: RoomInfo },
    Game { game: GameState },
    History { games: Vec<GameSummary> },
    Friends { data: FriendsData },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    BadRequest,
    Unauthorized,
    UnsupportedProtocol,
    NotFound,
    Forbidden,
    IllegalMove,
    NotYourTurn,
    /// The client's view of the game is out of date; a fresh snapshot follows.
    Stale,
    GameOver,
    RateLimited,
    Conflict,
    Internal,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// Public rooms waiting for an opponent (only while watching the lobby).
    Lobby {
        rooms: Vec<RoomInfo>,
    },
    /// Rooms created by me or reserved for me (invites).
    MyRooms {
        rooms: Vec<RoomInfo>,
    },
    /// The user's active games (sent after login and whenever the list changes).
    ActiveGames {
        games: Vec<GameSummary>,
    },
    /// A game I take part in changed.
    Game {
        game: GameState,
    },
    /// Someone joined my room: a game has started.
    RoomJoined {
        room_id: RoomId,
        game_id: GameId,
        opponent: UserInfo,
    },
    /// A friend invited me (also visible in [`Event::MyRooms`]).
    Invited {
        room: RoomInfo,
    },
    /// My invite was declined.
    InviteDeclined {
        room_id: RoomId,
        by: UserInfo,
    },
    Presence {
        user_id: UserId,
        online: bool,
    },
    Friends {
        data: FriendsData,
    },
    /// A friend request arrived.
    FriendRequest {
        from: UserInfo,
    },
}

impl ServerMsg {
    pub fn event(event: Event) -> ServerMsg {
        ServerMsg::Event { event }
    }
}

/// Normalises and validates a display name.
pub fn clean_name(raw: &str) -> Option<String> {
    let collapsed: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let n = collapsed.chars().count();
    if n == 0 || n > NAME_MAX_CHARS || collapsed.chars().any(|c| c.is_control()) {
        return None;
    }
    Some(collapsed)
}

/// Normalises a code typed by a user: uppercase, no separators.
pub fn normalize_code(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// Formats a code for display in groups of four: `ABCD-EFGH`.
pub fn format_code(code: &str) -> String {
    let chars: Vec<char> = code.chars().collect();
    chars
        .chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_messages() {
        let m = ClientMsg::Req {
            id: 7,
            cmd: Command::Move {
                game_id: "g".into(),
                ply: 3,
                uci: "e2e4".into(),
                cmd_id: "c".into(),
            },
        };
        let s = serde_json::to_string(&m).unwrap();
        assert_eq!(serde_json::from_str::<ClientMsg>(&s).unwrap(), m);

        let r = ServerMsg::Resp {
            id: 7,
            result: Response::Err {
                code: ErrorCode::Stale,
                message: "x".into(),
            },
        };
        let s = serde_json::to_string(&r).unwrap();
        assert!(s.contains("\"status\":\"err\""));
        assert_eq!(serde_json::from_str::<ServerMsg>(&s).unwrap(), r);

        let r = ServerMsg::Resp {
            id: 1,
            result: Response::Ok { data: None },
        };
        let s = serde_json::to_string(&r).unwrap();
        assert_eq!(serde_json::from_str::<ServerMsg>(&s).unwrap(), r);

        let e = ServerMsg::event(Event::Presence {
            user_id: "u".into(),
            online: true,
        });
        let s = serde_json::to_string(&e).unwrap();
        assert_eq!(serde_json::from_str::<ServerMsg>(&s).unwrap(), e);
    }

    #[test]
    fn names_and_codes() {
        assert_eq!(clean_name("  Anna   K "), Some("Anna K".into()));
        assert_eq!(clean_name(""), None);
        assert_eq!(clean_name(&"x".repeat(25)), None);
        assert_eq!(clean_name("Пётр"), Some("Пётр".into()));
        assert_eq!(normalize_code("ab12-cd34 "), "AB12CD34");
        assert_eq!(format_code("AB12CD34"), "AB12-CD34");
    }

    #[test]
    fn time_control() {
        assert_eq!(TimeControl::minutes(5, 3).label(), "5+3");
        assert_eq!(TimeControl::minutes(5, 3).pgn(), "300+3");
        assert!(
            !TimeControl {
                initial_ms: 1000,
                increment_ms: 0
            }
            .is_valid()
        );
        assert!(TimeControl::minutes(3, 0).is_valid());
    }
}
