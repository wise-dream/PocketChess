use super::*;

fn play(g: &mut Game, moves: &str) {
    for m in moves.split_whitespace() {
        g.play_uci(m).unwrap_or_else(|e| panic!("{m}: {e}"));
    }
}

#[test]
fn start_position_has_20_moves() {
    let g = Game::new();
    assert_eq!(g.legal_moves().len(), 20);
    assert_eq!(g.side_to_move(), Color::White);
    assert!(g.outcome().is_none());
}

#[test]
fn illegal_and_malformed_moves_rejected() {
    let mut g = Game::new();
    assert_eq!(g.play_uci("e2e5"), Err(MoveError::Illegal));
    assert_eq!(g.play_uci("e7e5"), Err(MoveError::Illegal)); // not black's turn
    assert_eq!(g.play_uci("zz"), Err(MoveError::Malformed));
    assert_eq!(g.play_uci("e2e4x"), Err(MoveError::Malformed));
    assert_eq!(g.ply(), 0);
}

#[test]
fn fools_mate() {
    let mut g = Game::new();
    play(&mut g, "f2f3 e7e5 g2g4 d8h4");
    assert_eq!(g.moves()[3].san, "Qh4#");
    assert_eq!(
        g.outcome(),
        Some(Outcome {
            result: GameResult::BlackWins,
            reason: EndReason::Checkmate
        })
    );
    assert_eq!(g.play_uci("a2a3"), Err(MoveError::GameOver));
}

#[test]
fn castling_uses_standard_uci() {
    let mut g = Game::new();
    play(&mut g, "e2e4 e7e5 g1f3 b8c6 f1c4 g8f6");
    assert!(g.legal_moves().iter().any(|m| m.to_string() == "e1g1"));
    let m = g.play_uci("e1g1").unwrap();
    assert_eq!(m.san, "O-O");
    assert!(m.castle);
    assert_eq!(m.uci, "e1g1");
    assert_eq!(
        g.piece_at(g.ply(), parse_sq("f1").unwrap()),
        Some((Color::White, PieceKind::Rook))
    );
}

#[test]
fn queenside_castling() {
    let mut g = Game::new();
    play(&mut g, "d2d4 d7d5 b1c3 b8c6 c1f4 c8f5 d1d2 d8d7");
    let m = g.play_uci("e1c1").unwrap();
    assert_eq!(m.san, "O-O-O");
}

#[test]
fn en_passant() {
    let mut g = Game::new();
    play(&mut g, "e2e4 a7a6 e4e5 d7d5");
    let m = g.play_uci("e5d6").unwrap();
    assert!(m.capture);
    assert_eq!(m.san, "exd6");
    assert_eq!(g.piece_at(g.ply(), parse_sq("d5").unwrap()), None);
}

#[test]
fn promotion_requires_piece_and_allows_underpromotion() {
    let mut g = Game::from_fen("8/P7/8/8/8/8/8/k6K w - - 0 1").unwrap();
    assert!(g.is_promotion(parse_sq("a7").unwrap(), parse_sq("a8").unwrap()));
    assert_eq!(g.play_uci("a7a8"), Err(MoveError::Illegal));
    let m = g.play_uci("a7a8n").unwrap();
    assert_eq!(m.san, "a8=N");
}

#[test]
fn stalemate() {
    let mut g = Game::from_fen("k7/8/1Q6/8/8/8/8/7K w - - 0 1").unwrap();
    play(&mut g, "b6c7");
    // a8 king: b8 attacked by queen c7, a7/b7 attacked
    assert_eq!(g.outcome().map(|o| o.reason), Some(EndReason::Stalemate));
}

#[test]
fn threefold_claim_and_fivefold_auto() {
    let mut g = Game::new();
    let cycle = "g1f3 g8f6 f3g1 f6g8";
    play(&mut g, cycle);
    assert_eq!(g.repetition_count(), 2);
    assert_eq!(g.claimable_draw(), None);
    play(&mut g, cycle);
    assert_eq!(g.repetition_count(), 3);
    assert_eq!(g.claimable_draw(), Some(EndReason::ThreefoldRepetition));
    assert!(g.outcome().is_none());
    play(&mut g, cycle);
    play(&mut g, cycle);
    assert_eq!(g.repetition_count(), 5);
    assert_eq!(
        g.outcome().map(|o| o.reason),
        Some(EndReason::FivefoldRepetition)
    );
}

#[test]
fn fifty_and_seventy_five_move_rules() {
    let fen = "k6r/8/8/8/8/8/1R6/K7 w - - 100 80";
    let mut g = Game::from_fen(fen).unwrap();
    assert_eq!(g.claimable_draw(), Some(EndReason::FiftyMoves));
    // Our halfmove counter is not capped at 100 (cozy-chess caps its own).
    for (i, m) in ["b2c2", "h8g8", "c2d2", "g8f8", "d2e2", "f8e8"]
        .iter()
        .enumerate()
    {
        g.play_uci(m).unwrap();
        assert_eq!(g.halfmove_clock(), 101 + i as u32);
    }
    let mut g = Game::from_fen(fen).unwrap();
    g.halfmoves = 149;
    g.play_uci("b2c2").unwrap();
    assert_eq!(
        g.outcome().map(|o| o.reason),
        Some(EndReason::SeventyFiveMoves)
    );
    // A pawn move or capture resets the counter.
    let mut g = Game::from_fen("k6r/p7/8/8/8/8/R7/K7 b - - 100 80").unwrap();
    g.play_uci("a7a6").unwrap();
    assert_eq!(g.halfmove_clock(), 0);
}

#[test]
fn en_passant_square_only_counts_when_capturable() {
    // After 1.e4 no black pawn can capture en passant: e3 must not affect repetition.
    let mut g = Game::new();
    play(&mut g, "e2e4 g8f6 g1f3 f6g8 f3g1 g8f6 g1f3 f6g8 f3g1");
    // Position after 1.e4 (black to move) occurred at ply 1, 5 and 9.
    assert_eq!(g.repetition_count(), 3);
}

#[test]
fn dead_positions() {
    let dead = [
        "k7/8/8/8/8/8/8/7K w - - 0 1",
        "k7/8/8/8/8/8/8/6NK w - - 0 1",
        "k7/8/8/8/8/8/8/6BK w - - 0 1",
        "kb6/8/8/8/8/8/8/6BK w - - 0 1", // b8 dark? a8 is light... check both on same colour below
    ];
    for fen in &dead[..3] {
        assert!(is_dead_position(&fen.parse().unwrap()), "{fen}");
    }
    // b8 and g1 are both dark squares
    assert!(is_dead_position(&dead[3].parse().unwrap()));
    // opposite-coloured bishops: not dead
    assert!(!is_dead_position(
        &"k1b5/8/8/8/8/8/8/6BK w - - 0 1".parse().unwrap()
    ));
    assert!(!is_dead_position(
        &"k7/8/8/8/8/8/8/5NNK w - - 0 1".parse().unwrap()
    ));
    assert!(!is_dead_position(
        &"k7/p7/8/8/8/8/8/7K w - - 0 1".parse().unwrap()
    ));
}

#[test]
fn dead_position_after_capture_ends_game() {
    let mut g = Game::from_fen("k7/8/8/8/8/8/1r6/KN6 w - - 0 1").unwrap();
    play(&mut g, "a1b2");
    assert_eq!(g.outcome().map(|o| o.reason), Some(EndReason::DeadPosition));
}

#[test]
fn timeout_mating_material() {
    let g = Game::from_fen("k7/8/8/8/8/8/8/6NK w - - 0 1").unwrap();
    assert!(!g.can_mate(Color::White));
    assert!(!g.can_mate(Color::Black));
    let g = Game::from_fen("k7/p7/8/8/8/8/8/6NK w - - 0 1").unwrap();
    assert!(g.can_mate(Color::White)); // helpmate possible with black pawn
    assert!(g.can_mate(Color::Black));
    let g = Game::from_fen("k7/8/8/8/8/8/8/5RK1 w - - 0 1").unwrap();
    assert!(g.can_mate(Color::White));
}

#[test]
fn pgn_export() {
    let mut g = Game::new();
    play(&mut g, "f2f3 e7e5 g2g4 d8h4");
    let h = PgnHeaders {
        event: "Casual".into(),
        site: "Pocket Chess".into(),
        date: "2026.12.09".into(),
        white: "Alice".into(),
        black: "Bob \"B\"".into(),
        ..Default::default()
    };
    let pgn = g.pgn(&h, g.outcome().map(|o| o.result));
    assert!(pgn.contains("[White \"Alice\"]"));
    assert!(pgn.contains("[Black \"Bob \\\"B\\\"\"]"));
    assert!(pgn.contains("1. f3 e5 2. g4 Qh4# 0-1"));
}

#[test]
fn fen_and_replay() {
    let mut g = Game::new();
    play(&mut g, "e2e4");
    assert!(
        g.fen()
            .starts_with("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq")
    );
    assert_eq!(
        g.fen_at(0),
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"
    );
    let g2 = Game::from_uci_moves(&["e2e4", "e7e5"]).unwrap();
    assert_eq!(g2.ply(), 2);
}

#[test]
fn checked_king_square() {
    let mut g = Game::new();
    play(&mut g, "e2e4 f7f6 d1h5");
    assert_eq!(g.checked_king_at(3), Some(parse_sq("e8").unwrap()));
    assert!(g.moves()[2].check);
}

#[test]
fn color_and_result_roundtrip() {
    for r in [
        GameResult::WhiteWins,
        GameResult::BlackWins,
        GameResult::Draw,
    ] {
        assert_eq!(GameResult::parse_pgn(r.pgn()), Some(r));
    }
    for e in [
        EndReason::Checkmate,
        EndReason::TimeoutInsufficientMaterial,
        EndReason::Aborted,
    ] {
        assert_eq!(EndReason::parse(e.as_str()), Some(e));
    }
}
