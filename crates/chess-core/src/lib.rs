//! Chess rules for Pocket Chess.
//!
//! Move generation and validation are delegated to [`cozy_chess`]. This crate adds
//! the parts of the FIDE Laws that a move generator does not track by itself:
//! repetition history, the 50/75-move rules (with an uncapped halfmove counter),
//! dead positions, standard-UCI castling notation, SAN, PGN and FEN export.

use cozy_chess::util::{display_san_move, display_uci_move, parse_uci_move};
use cozy_chess::{Board, Move, Piece};
use serde::{Deserialize, Serialize};
use std::fmt;

pub use cozy_chess;

/// Side colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Color {
    White,
    Black,
}

impl Color {
    pub fn opposite(self) -> Color {
        match self {
            Color::White => Color::Black,
            Color::Black => Color::White,
        }
    }
    pub fn from_cozy(c: cozy_chess::Color) -> Color {
        match c {
            cozy_chess::Color::White => Color::White,
            cozy_chess::Color::Black => Color::Black,
        }
    }
    pub fn to_cozy(self) -> cozy_chess::Color {
        match self {
            Color::White => cozy_chess::Color::White,
            Color::Black => cozy_chess::Color::Black,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Color::White => "white",
            Color::Black => "black",
        }
    }
    pub fn parse(s: &str) -> Option<Color> {
        match s {
            "white" | "w" => Some(Color::White),
            "black" | "b" => Some(Color::Black),
            _ => None,
        }
    }
}

/// Final result of a game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameResult {
    WhiteWins,
    BlackWins,
    Draw,
}

impl GameResult {
    pub fn win_for(c: Color) -> GameResult {
        match c {
            Color::White => GameResult::WhiteWins,
            Color::Black => GameResult::BlackWins,
        }
    }
    pub fn pgn(self) -> &'static str {
        match self {
            GameResult::WhiteWins => "1-0",
            GameResult::BlackWins => "0-1",
            GameResult::Draw => "1/2-1/2",
        }
    }
    pub fn parse_pgn(s: &str) -> Option<GameResult> {
        match s {
            "1-0" => Some(GameResult::WhiteWins),
            "0-1" => Some(GameResult::BlackWins),
            "1/2-1/2" => Some(GameResult::Draw),
            _ => None,
        }
    }
    pub fn winner(self) -> Option<Color> {
        match self {
            GameResult::WhiteWins => Some(Color::White),
            GameResult::BlackWins => Some(Color::Black),
            GameResult::Draw => None,
        }
    }
}

/// Why a game ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    Checkmate,
    Resignation,
    Timeout,
    Stalemate,
    Agreement,
    /// Claimed by a player: the position occurred three times.
    ThreefoldRepetition,
    /// Automatic: the position occurred five times.
    FivefoldRepetition,
    /// Claimed by a player: 50 moves by each side without capture or pawn move.
    FiftyMoves,
    /// Automatic: 75 moves by each side without capture or pawn move.
    SeventyFiveMoves,
    /// Automatic: neither side can checkmate by any sequence of legal moves.
    DeadPosition,
    /// Flag fell, but the opponent has no mating material.
    TimeoutInsufficientMaterial,
    /// Game cancelled before it really started.
    Aborted,
}

impl EndReason {
    pub fn as_str(self) -> &'static str {
        match self {
            EndReason::Checkmate => "checkmate",
            EndReason::Resignation => "resignation",
            EndReason::Timeout => "timeout",
            EndReason::Stalemate => "stalemate",
            EndReason::Agreement => "agreement",
            EndReason::ThreefoldRepetition => "threefold_repetition",
            EndReason::FivefoldRepetition => "fivefold_repetition",
            EndReason::FiftyMoves => "fifty_moves",
            EndReason::SeventyFiveMoves => "seventy_five_moves",
            EndReason::DeadPosition => "dead_position",
            EndReason::TimeoutInsufficientMaterial => "timeout_insufficient_material",
            EndReason::Aborted => "aborted",
        }
    }
    pub fn parse(s: &str) -> Option<EndReason> {
        use EndReason::*;
        Some(match s {
            "checkmate" => Checkmate,
            "resignation" => Resignation,
            "timeout" => Timeout,
            "stalemate" => Stalemate,
            "agreement" => Agreement,
            "threefold_repetition" => ThreefoldRepetition,
            "fivefold_repetition" => FivefoldRepetition,
            "fifty_moves" => FiftyMoves,
            "seventy_five_moves" => SeventyFiveMoves,
            "dead_position" => DeadPosition,
            "timeout_insufficient_material" => TimeoutInsufficientMaterial,
            "aborted" => Aborted,
            _ => return None,
        })
    }
}

/// Result + reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub result: GameResult,
    pub reason: EndReason,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MoveError {
    #[error("malformed move")]
    Malformed,
    #[error("illegal move")]
    Illegal,
    #[error("the game is already over")]
    GameOver,
}

/// Kind of piece, independent from cozy-chess (used by the UI and protocol).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PieceKind {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

impl PieceKind {
    pub fn from_cozy(p: Piece) -> PieceKind {
        match p {
            Piece::Pawn => PieceKind::Pawn,
            Piece::Knight => PieceKind::Knight,
            Piece::Bishop => PieceKind::Bishop,
            Piece::Rook => PieceKind::Rook,
            Piece::Queen => PieceKind::Queen,
            Piece::King => PieceKind::King,
        }
    }
    pub fn to_cozy(self) -> Piece {
        match self {
            PieceKind::Pawn => Piece::Pawn,
            PieceKind::Knight => Piece::Knight,
            PieceKind::Bishop => Piece::Bishop,
            PieceKind::Rook => Piece::Rook,
            PieceKind::Queen => Piece::Queen,
            PieceKind::King => Piece::King,
        }
    }
    pub fn uci_char(self) -> char {
        match self {
            PieceKind::Pawn => 'p',
            PieceKind::Knight => 'n',
            PieceKind::Bishop => 'b',
            PieceKind::Rook => 'r',
            PieceKind::Queen => 'q',
            PieceKind::King => 'k',
        }
    }
}

/// A square index 0..64, a1 = 0, h8 = 63.
pub type Sq = u8;

pub fn sq_name(sq: Sq) -> String {
    let f = (b'a' + sq % 8) as char;
    let r = (b'1' + sq / 8) as char;
    format!("{f}{r}")
}

pub fn parse_sq(s: &str) -> Option<Sq> {
    let b = s.as_bytes();
    if b.len() != 2 || !(b'a'..=b'h').contains(&b[0]) || !(b'1'..=b'8').contains(&b[1]) {
        return None;
    }
    Some((b[1] - b'1') * 8 + (b[0] - b'a'))
}

fn to_cozy_sq(sq: Sq) -> cozy_chess::Square {
    cozy_chess::Square::index(sq as usize)
}

/// A legal move in standard UCI form (castling as king two squares).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UciMove {
    pub from: Sq,
    pub to: Sq,
    pub promotion: Option<PieceKind>,
}

impl UciMove {
    pub fn parse(s: &str) -> Option<UciMove> {
        if !(4..=5).contains(&s.len()) || !s.is_ascii() {
            return None;
        }
        let from = parse_sq(&s[0..2])?;
        let to = parse_sq(&s[2..4])?;
        let promotion = match s.as_bytes().get(4) {
            None => None,
            Some(b'q') => Some(PieceKind::Queen),
            Some(b'r') => Some(PieceKind::Rook),
            Some(b'b') => Some(PieceKind::Bishop),
            Some(b'n') => Some(PieceKind::Knight),
            Some(_) => return None,
        };
        Some(UciMove {
            from,
            to,
            promotion,
        })
    }
}

impl fmt::Display for UciMove {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", sq_name(self.from), sq_name(self.to))?;
        if let Some(p) = self.promotion {
            write!(f, "{}", p.uci_char())?;
        }
        Ok(())
    }
}

/// One played move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayedMove {
    /// Standard UCI (castling `e1g1`).
    pub uci: String,
    pub san: String,
    pub from: Sq,
    pub to: Sq,
    pub capture: bool,
    pub check: bool,
    pub castle: bool,
}

/// A game in progress: the start position plus all moves played so far.
#[derive(Clone, Debug)]
pub struct Game {
    start: Board,
    board: Board,
    moves: Vec<PlayedMove>,
    /// Repetition keys of every position, including the start position.
    keys: Vec<u64>,
    /// Halfmove clock not capped at 100, for the 75-move rule.
    halfmoves: u32,
    /// Board after each ply; `boards[0]` is the start.
    boards: Vec<Board>,
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

/// Repetition key per FIDE 9.2: placement, side to move, castling rights and a
/// *capturable* en-passant square. `Board::hash_without_ep` + `en_passant` gives that,
/// because cozy-chess only records an en-passant file when a capture is possible.
fn repetition_key(b: &Board) -> u64 {
    let ep = match b.en_passant() {
        Some(f) => {
            let rank = cozy_chess::Rank::Sixth.relative_to(b.side_to_move());
            let target = cozy_chess::Square::new(f, rank);
            let pawns = b.colored_pieces(b.side_to_move(), Piece::Pawn);
            let mut capturable = false;
            b.generate_moves_for(pawns, |pm| {
                capturable |= pm.to.has(target);
                capturable
            });
            if capturable { f as u64 + 1 } else { 0 }
        }
        None => 0,
    };
    b.hash_without_ep() ^ ep.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

impl Game {
    pub fn new() -> Game {
        Self::from_board(Board::default())
    }

    pub fn from_fen(fen: &str) -> Result<Game, MoveError> {
        let board = Board::from_fen(fen, false).map_err(|_| MoveError::Malformed)?;
        Ok(Self::from_board(board))
    }

    fn from_board(board: Board) -> Game {
        let halfmoves = board.halfmove_clock() as u32;
        Game {
            keys: vec![repetition_key(&board)],
            boards: vec![board.clone()],
            start: board.clone(),
            board,
            moves: Vec::new(),
            halfmoves,
        }
    }

    /// Replays a list of UCI moves from the start position.
    pub fn from_uci_moves<S: AsRef<str>>(moves: &[S]) -> Result<Game, MoveError> {
        let mut g = Game::new();
        for m in moves {
            g.play_uci(m.as_ref())?;
        }
        Ok(g)
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn moves(&self) -> &[PlayedMove] {
        &self.moves
    }

    pub fn ply(&self) -> usize {
        self.moves.len()
    }

    pub fn side_to_move(&self) -> Color {
        Color::from_cozy(self.board.side_to_move())
    }

    pub fn fen(&self) -> String {
        format!("{}", self.board)
    }

    /// FEN of the position after `ply` half-moves (0 = start).
    pub fn fen_at(&self, ply: usize) -> String {
        format!("{}", self.boards[ply.min(self.moves.len())])
    }

    /// Board after `ply` half-moves (0 = start).
    pub fn board_at(&self, ply: usize) -> &Board {
        &self.boards[ply.min(self.moves.len())]
    }

    pub fn in_check(&self) -> bool {
        !self.board.checkers().is_empty()
    }

    /// Square of the king of the side to move if it is in check.
    pub fn checked_king_at(&self, ply: usize) -> Option<Sq> {
        let b = self.board_at(ply);
        if b.checkers().is_empty() {
            None
        } else {
            Some(b.king(b.side_to_move()) as u8)
        }
    }

    /// Piece on a square at the given ply.
    pub fn piece_at(&self, ply: usize, sq: Sq) -> Option<(Color, PieceKind)> {
        let b = self.board_at(ply);
        let s = to_cozy_sq(sq);
        Some((
            Color::from_cozy(b.color_on(s)?),
            PieceKind::from_cozy(b.piece_on(s)?),
        ))
    }

    /// All legal moves in standard UCI form.
    pub fn legal_moves(&self) -> Vec<UciMove> {
        let mut out = Vec::with_capacity(48);
        self.board.generate_moves(|pm| {
            for mv in pm {
                out.push(self.to_uci(mv));
            }
            false
        });
        out
    }

    fn to_uci(&self, mv: Move) -> UciMove {
        let s = display_uci_move(&self.board, mv).to_string();
        UciMove::parse(&s).expect("cozy-chess produced valid uci")
    }

    /// Legal destinations from `from` (UCI form, promotions collapsed).
    pub fn legal_targets(&self, from: Sq) -> Vec<Sq> {
        let mut v: Vec<Sq> = self
            .legal_moves()
            .into_iter()
            .filter(|m| m.from == from)
            .map(|m| m.to)
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Whether moving `from`→`to` is a promotion (requires choosing a piece).
    pub fn is_promotion(&self, from: Sq, to: Sq) -> bool {
        self.legal_moves()
            .iter()
            .any(|m| m.from == from && m.to == to && m.promotion.is_some())
    }

    /// Plays a move in standard UCI. Returns the played move.
    pub fn play_uci(&mut self, uci: &str) -> Result<PlayedMove, MoveError> {
        if self.outcome().is_some() {
            return Err(MoveError::GameOver);
        }
        let uci = uci.trim();
        if UciMove::parse(uci).is_none() {
            return Err(MoveError::Malformed);
        }
        let mv = parse_uci_move(&self.board, uci).map_err(|_| MoveError::Malformed)?;
        if !self.board.is_legal(mv) {
            return Err(MoveError::Illegal);
        }
        let std = self.to_uci(mv);
        let san = display_san_move(&self.board, mv).to_string();
        let moved = self.board.piece_on(mv.from);
        let capture = self.board.color_on(mv.to) == Some(!self.board.side_to_move())
            || (moved == Some(Piece::Pawn) && mv.from.file() != mv.to.file());
        let castle = moved == Some(Piece::King)
            && self.board.color_on(mv.to) == Some(self.board.side_to_move());
        let reset = capture || moved == Some(Piece::Pawn);
        self.board.play_unchecked(mv);
        self.halfmoves = if reset { 0 } else { self.halfmoves + 1 };
        self.keys.push(repetition_key(&self.board));
        self.boards.push(self.board.clone());
        let pm = PlayedMove {
            uci: std.to_string(),
            san,
            from: std.from,
            to: std.to,
            capture,
            check: !self.board.checkers().is_empty(),
            castle,
        };
        self.moves.push(pm.clone());
        Ok(pm)
    }

    /// How many times the current position has occurred (including now).
    pub fn repetition_count(&self) -> usize {
        let cur = *self.keys.last().unwrap();
        // Only positions since the last irreversible move can repeat, but the key
        // comparison is exact anyway, so a full scan is correct (and cheap).
        self.keys.iter().filter(|&&k| k == cur).count()
    }

    pub fn halfmove_clock(&self) -> u32 {
        self.halfmoves
    }

    fn has_legal_moves(&self) -> bool {
        self.board.generate_moves(|_| true)
    }

    /// Outcome decided by the rules alone (no claims, no clocks, no resignations).
    pub fn outcome(&self) -> Option<Outcome> {
        let stm = self.side_to_move();
        if !self.has_legal_moves() {
            return Some(if self.in_check() {
                Outcome {
                    result: GameResult::win_for(stm.opposite()),
                    reason: EndReason::Checkmate,
                }
            } else {
                Outcome {
                    result: GameResult::Draw,
                    reason: EndReason::Stalemate,
                }
            });
        }
        let draw = |reason| {
            Some(Outcome {
                result: GameResult::Draw,
                reason,
            })
        };
        if is_dead_position(&self.board) {
            return draw(EndReason::DeadPosition);
        }
        if self.repetition_count() >= 5 {
            return draw(EndReason::FivefoldRepetition);
        }
        // 9.6.2: 75 moves; a checkmate on the 75th move takes precedence (handled above).
        if self.halfmoves >= 150 {
            return draw(EndReason::SeventyFiveMoves);
        }
        None
    }

    /// A draw the side to move (or either player, per our simplified rule) may claim now.
    pub fn claimable_draw(&self) -> Option<EndReason> {
        if self.outcome().is_some() {
            return None;
        }
        if self.repetition_count() >= 3 {
            Some(EndReason::ThreefoldRepetition)
        } else if self.halfmoves >= 100 {
            Some(EndReason::FiftyMoves)
        } else {
            None
        }
    }

    /// Whether `color` still has material that could ever deliver mate
    /// (used when the opponent's flag falls).
    pub fn can_mate(&self, color: Color) -> bool {
        can_possibly_mate(&self.board, color.to_cozy())
    }

    /// PGN text for the game.
    pub fn pgn(&self, headers: &PgnHeaders, result: Option<GameResult>) -> String {
        let mut s = String::new();
        let res = result.map(|r| r.pgn()).unwrap_or("*");
        let tag = |s: &mut String, k: &str, v: &str| {
            let v = v.replace('\\', "\\\\").replace('"', "\\\"");
            s.push_str(&format!("[{k} \"{v}\"]\n"));
        };
        tag(&mut s, "Event", &headers.event);
        tag(&mut s, "Site", &headers.site);
        tag(&mut s, "Date", &headers.date);
        tag(&mut s, "Round", "-");
        tag(&mut s, "White", &headers.white);
        tag(&mut s, "Black", &headers.black);
        tag(&mut s, "Result", res);
        if let Some(tc) = &headers.time_control {
            tag(&mut s, "TimeControl", tc);
        }
        if let Some(t) = &headers.termination {
            tag(&mut s, "Termination", t);
        }
        if self.start != Board::default() {
            tag(&mut s, "SetUp", "1");
            tag(&mut s, "FEN", &format!("{}", self.start));
        }
        s.push('\n');
        let mut line = String::new();
        let mut body = String::new();
        let first_black = self.start.side_to_move() == cozy_chess::Color::Black;
        let start_no = self.start.fullmove_number() as usize;
        for (i, m) in self.moves.iter().enumerate() {
            let idx = i + first_black as usize;
            let mut tok = String::new();
            if idx.is_multiple_of(2) {
                tok.push_str(&format!("{}. ", start_no + idx / 2));
            } else if i == 0 {
                tok.push_str(&format!("{}... ", start_no + idx / 2));
            }
            tok.push_str(&m.san);
            push_wrapped(&mut body, &mut line, &tok);
        }
        push_wrapped(&mut body, &mut line, res);
        body.push_str(&line);
        s.push_str(body.trim_end());
        s.push('\n');
        s
    }
}

fn push_wrapped(body: &mut String, line: &mut String, tok: &str) {
    if !line.is_empty() && line.len() + 1 + tok.len() > 79 {
        body.push_str(line);
        body.push('\n');
        line.clear();
    }
    if !line.is_empty() {
        line.push(' ');
    }
    line.push_str(tok);
}

/// Headers for PGN export.
#[derive(Clone, Debug, Default)]
pub struct PgnHeaders {
    pub event: String,
    pub site: String,
    /// `YYYY.MM.DD`
    pub date: String,
    pub white: String,
    pub black: String,
    pub time_control: Option<String>,
    pub termination: Option<String>,
}

/// Dead position by insufficient material (FIDE 5.2.2), covering the standard cases:
/// K v K, K+minor v K, and any number of bishops all on squares of one colour.
pub fn is_dead_position(b: &Board) -> bool {
    use cozy_chess::BitBoard;
    let heavy = b.pieces(Piece::Pawn) | b.pieces(Piece::Rook) | b.pieces(Piece::Queen);
    if !heavy.is_empty() {
        return false;
    }
    let knights = b.pieces(Piece::Knight);
    let bishops = b.pieces(Piece::Bishop);
    let minors = knights.len() + bishops.len();
    if minors <= 1 {
        return true;
    }
    if knights.is_empty() {
        let on_light = (bishops & BitBoard::LIGHT_SQUARES).len();
        let on_dark = (bishops & BitBoard::DARK_SQUARES).len();
        return on_light == 0 || on_dark == 0;
    }
    false
}

/// Conservative test whether `color` could ever checkmate (for timeout adjudication).
/// Returns `false` only when mate is clearly impossible.
fn can_possibly_mate(b: &Board, color: cozy_chess::Color) -> bool {
    use cozy_chess::BitBoard;
    let own = b.colors(color);
    let opp = b.colors(!color);
    let own_heavy = own & (b.pieces(Piece::Pawn) | b.pieces(Piece::Rook) | b.pieces(Piece::Queen));
    if !own_heavy.is_empty() {
        return true;
    }
    let own_n = (own & b.pieces(Piece::Knight)).len();
    let own_b = own & b.pieces(Piece::Bishop);
    if own_n == 0 && own_b.is_empty() {
        return false; // bare king
    }
    let opp_non_king = opp & !b.pieces(Piece::King);
    if own_n == 1 && own_b.is_empty() {
        // K+N can only mate if the opponent has pieces to block their own king.
        return !opp_non_king.is_empty();
    }
    if own_n == 0 {
        // Bishops only: impossible if all bishops on the board share one colour
        // and the opponent has nothing but those bishops.
        let all_b = b.pieces(Piece::Bishop);
        let one_colour = (all_b & BitBoard::LIGHT_SQUARES).is_empty()
            || (all_b & BitBoard::DARK_SQUARES).is_empty();
        let opp_only_bishops = (opp_non_king & !b.pieces(Piece::Bishop)).is_empty();
        return !(one_colour && opp_only_bishops);
    }
    true
}

#[cfg(test)]
mod tests;
