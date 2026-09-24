//! Client-side copy of server data.

use chess_core::{Color, Game, PlayedMove};
use protocol::*;
use std::collections::HashMap;
use std::time::Instant;

/// A move sent to the server and not yet confirmed.
#[derive(Clone, Debug)]
pub struct PendingMove {
    pub uci: String,
    pub cmd_id: String,
    /// Number of moves on the board when it was made.
    pub ply: usize,
}

/// Piece slide animation.
#[derive(Clone, Copy, Debug)]
pub struct Anim {
    pub from: chess_core::Sq,
    pub to: chess_core::Sq,
    /// Ply of the position the animation leads to.
    pub ply: usize,
    pub start: f64,
}

pub struct GameView {
    pub state: GameState,
    /// Server position.
    pub game: Game,
    /// Server position plus our pending move (what is displayed).
    pub display: Game,
    pub pending: Option<PendingMove>,
    pub received_at: Instant,
    /// Ply being viewed when browsing history; `None` = live.
    pub view_ply: Option<usize>,
    pub anim: Option<Anim>,
}

impl GameView {
    pub fn new(state: GameState) -> Option<GameView> {
        let game = Game::from_uci_moves(&state.moves).ok()?;
        Some(GameView {
            display: game.clone(),
            game,
            state,
            pending: None,
            received_at: Instant::now(),
            view_ply: None,
            anim: None,
        })
    }

    /// Applies a newer snapshot. Returns the moves that were added (for sounds/animation).
    pub fn apply(&mut self, state: GameState) -> Option<Vec<PlayedMove>> {
        if state.version <= self.state.version && state.id == self.state.id {
            // Still refresh clock base and presence if it's the same version re-sent.
            if state.version == self.state.version {
                self.state.white.online = state.white.online;
                self.state.black.online = state.black.online;
            }
            return None;
        }
        let game = Game::from_uci_moves(&state.moves).ok()?;
        let old_ply = self.game.ply();
        let added: Vec<PlayedMove> = if game.ply() >= old_ply {
            game.moves()[old_ply..].to_vec()
        } else {
            Vec::new()
        };
        if let Some(p) = &self.pending
            && (game.ply() > p.ply || state.status == GameStatus::Finished)
        {
            self.pending = None;
        }
        self.game = game;
        self.state = state;
        self.received_at = Instant::now();
        self.rebuild_display();
        if let Some(v) = self.view_ply
            && v >= self.game.ply()
        {
            self.view_ply = None;
        }
        Some(added)
    }

    pub fn rebuild_display(&mut self) {
        self.display = self.game.clone();
        if let Some(p) = &self.pending
            && self.display.play_uci(&p.uci).is_err()
        {
            self.pending = None;
            self.display = self.game.clone();
        }
    }

    pub fn my_color(&self, me: &str) -> Option<Color> {
        self.state.color_of(me)
    }

    pub fn is_active(&self) -> bool {
        self.state.status == GameStatus::Active
    }

    /// True when it is `me`'s turn in the live position and nothing is pending.
    pub fn my_turn(&self, me: &str) -> bool {
        self.is_active()
            && self.pending.is_none()
            && self.my_color(me) == Some(self.display.side_to_move())
    }

    pub fn shown_ply(&self) -> usize {
        self.view_ply
            .unwrap_or(self.display.ply())
            .min(self.display.ply())
    }

    /// Remaining clock time in ms for `c`, counted down locally since the snapshot.
    pub fn remaining_ms(&self, c: Color) -> Option<u64> {
        let clock = self.state.clock?;
        let base = match c {
            Color::White => clock.white_ms,
            Color::Black => clock.black_ms,
        };
        if clock.running == Some(c) && self.pending.is_none() {
            Some(base.saturating_sub(self.received_at.elapsed().as_millis() as u64))
        } else {
            Some(base)
        }
    }

    pub fn opponent<'a>(&'a self, me: &str) -> &'a PlayerInfo {
        match self.my_color(me) {
            Some(Color::White) => &self.state.black,
            _ => &self.state.white,
        }
    }
}

#[derive(Default)]
pub struct Store {
    pub me: Option<Me>,
    pub lobby: Vec<RoomInfo>,
    pub lobby_loaded: bool,
    pub my_rooms: Vec<RoomInfo>,
    pub active: Vec<GameSummary>,
    pub active_loaded: bool,
    pub games: HashMap<GameId, GameView>,
    pub friends: FriendsData,
    pub history: Vec<GameSummary>,
    pub history_loaded: bool,
    pub history_more: bool,
    pub presence: HashMap<UserId, bool>,
}

impl Store {
    pub fn me_id(&self) -> &str {
        self.me.as_ref().map(|m| m.id.as_str()).unwrap_or("")
    }

    pub fn set_presence(&mut self, user: &str, online: bool) {
        self.presence.insert(user.to_string(), online);
        for g in self.games.values_mut() {
            if g.state.white.id == user {
                g.state.white.online = online;
            }
            if g.state.black.id == user {
                g.state.black.online = online;
            }
        }
        for g in &mut self.active {
            if g.white.id == user {
                g.white.online = online;
            }
            if g.black.id == user {
                g.black.online = online;
            }
        }
        for f in &mut self.friends.friends {
            if f.user.id == user && f.state == FriendState::Friend {
                f.online = online;
            }
        }
    }

    /// Invitations addressed to me.
    pub fn invites(&self) -> Vec<&RoomInfo> {
        let me = self.me_id();
        self.my_rooms
            .iter()
            .filter(|r| r.invitee.as_ref().is_some_and(|i| i.id == me))
            .collect()
    }

    /// Rooms I created.
    pub fn own_rooms(&self) -> Vec<&RoomInfo> {
        let me = self.me_id();
        self.my_rooms
            .iter()
            .filter(|r| r.creator.id == me)
            .collect()
    }

    pub fn clear_session(&mut self) {
        *self = Store::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(moves: &[&str], version: u64) -> GameState {
        GameState {
            id: "g".into(),
            white: PlayerInfo {
                id: "w".into(),
                name: "W".into(),
                online: true,
            },
            black: PlayerInfo {
                id: "b".into(),
                name: "B".into(),
                online: true,
            },
            time: None,
            moves: moves.iter().map(|s| s.to_string()).collect(),
            status: GameStatus::Active,
            result: None,
            reason: None,
            draw_offer: None,
            rematch_offer: None,
            rematch_game: None,
            clock: None,
            version,
            created_at: 0,
            updated_at: 0,
            ended_at: None,
        }
    }

    #[test]
    fn versions_and_pending() {
        let mut g = GameView::new(state(&[], 1)).unwrap();
        assert!(g.my_turn("w"));
        g.pending = Some(PendingMove {
            uci: "e2e4".into(),
            cmd_id: "c".into(),
            ply: 0,
        });
        g.rebuild_display();
        assert_eq!(g.display.ply(), 1);
        assert!(!g.my_turn("w"));
        // Old/duplicate snapshot is ignored.
        assert!(g.apply(state(&[], 1)).is_none());
        // Confirmation clears pending.
        let added = g.apply(state(&["e2e4"], 2)).unwrap();
        assert_eq!(added.len(), 1);
        assert!(g.pending.is_none());
        assert!(g.my_turn("b"));
        // Reordered older snapshot does not roll back.
        assert!(g.apply(state(&[], 1)).is_none());
        assert_eq!(g.game.ply(), 1);
    }

    #[test]
    fn invalid_pending_is_dropped() {
        let mut g = GameView::new(state(&["e2e4"], 2)).unwrap();
        g.pending = Some(PendingMove {
            uci: "e2e4".into(),
            cmd_id: "c".into(),
            ply: 1,
        });
        g.rebuild_display();
        assert!(g.pending.is_none());
    }
}
