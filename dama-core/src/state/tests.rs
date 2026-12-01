use super::*;

fn find_move(gs: &GameState, from: Square, to: Square) -> Option<Move> {
    gs.legal_moves()
        .into_iter()
        .find(|m| m.from == from && m.to == to)
}

/// A game with the standard bookkeeping but an empty board.
fn empty_state() -> GameState {
    let mut gs = GameState::new();
    gs.board = [[None; 8]; 8];
    gs
}

#[test]
fn from_board_tracks_kings_and_starts_clean() {
    let mut board = [[None; 8]; 8];
    board[0][0] = Some(Piece::new(Color::Black, Kind::King));
    board[7][7] = Some(Piece::new(Color::White, Kind::King));
    let gs = GameState::from_board(board, Color::Black);

    assert_eq!(gs.side_to_move(), Color::Black);
    assert_eq!(gs.king_of(Color::Black), Some((0, 0)));
    assert_eq!(gs.king_of(Color::White), Some((7, 7)));
    assert_eq!(gs.board()[7][7].map(|p| p.kind), Some(Kind::King));
    assert_eq!(gs.en_passant(), None);
    assert_eq!(gs.move_count(), 0);
    assert_eq!(gs.promotion_count(Color::White), 0);
}

#[test]
fn initial_position_has_twelve_pieces_each() {
    let gs = GameState::new();
    let mut w = 0;
    let mut b = 0;
    for row in &gs.board {
        for p in row.iter().flatten() {
            match p.color {
                Color::White => w += 1,
                Color::Black => b += 1,
            }
        }
    }
    assert_eq!((w, b), (12, 12));
}

#[test]
fn white_pawn_push_and_double_push() {
    let gs = GameState::new();
    // rank-2 pawn (row 6, col 1) can push one or two
    assert!(find_move(&gs, (6, 1), (5, 1)).is_some());
    assert!(find_move(&gs, (6, 1), (4, 1)).is_some());
    // rank-3 pawn (row 5, col 0) can only push one
    assert!(find_move(&gs, (5, 0), (4, 0)).is_some());
    assert!(find_move(&gs, (5, 0), (3, 0)).is_none());
}

#[test]
fn en_passant_round_trip() {
    let mut gs = GameState::new();
    // Clear the lane for a black double push from its start rank and
    // park a white pawn beside the square it passes over.
    gs.board[1][3] = Some(Piece::new(Color::Black, Kind::Pawn));
    gs.board[2][3] = None;
    gs.board[3][3] = None;
    gs.board[3][2] = Some(Piece::new(Color::White, Kind::Pawn));
    gs.white_to_move = false;

    let double_push = find_move(&gs, (1, 3), (3, 3)).unwrap();
    assert!(matches!(gs.apply(double_push), Outcome::Continue { .. }));
    assert_eq!(gs.en_passant, Some((2, 3)));

    // White can capture the passing pawn on (2, 3). That square is also a
    // legal non-capturing dama step for this pawn, but `legal_moves`
    // collapses the duplicate from/to in favour of the capture.
    let here: Vec<Move> = gs
        .legal_moves()
        .into_iter()
        .filter(|m| m.from == (3, 2) && m.to == (2, 3))
        .collect();
    assert_eq!(here.len(), 1, "duplicate from/to should be collapsed");
    let ep = here[0];
    assert_eq!(
        ep.captured.map(|(p, sq)| (p.color, sq)),
        Some((Color::Black, (3, 3)))
    );
    gs.apply(ep);
    assert!(gs.board[3][3].is_none());
    assert_eq!(
        gs.board[2][3].map(|p| (p.color, p.kind)),
        Some((Color::White, Kind::Pawn))
    );

    // Undo restores the captured pawn and the en-passant square...
    gs.undo();
    assert_eq!(
        gs.board[3][3].map(|p| (p.color, p.kind)),
        Some((Color::Black, Kind::Pawn))
    );
    assert_eq!(
        gs.board[3][2].map(|p| (p.color, p.kind)),
        Some((Color::White, Kind::Pawn))
    );
    assert_eq!(gs.en_passant, Some((2, 3)));

    // ...and undoing the double push restores the start position.
    gs.undo();
    assert_eq!(
        gs.board[1][3].map(|p| (p.color, p.kind)),
        Some((Color::Black, Kind::Pawn))
    );
    assert!(gs.board[3][3].is_none());
    assert_eq!(gs.en_passant, None);
}

#[test]
fn pinned_en_passant_does_not_hide_the_legal_dama_step() {
    let mut gs = empty_state();
    gs.white_king = Some((3, 1));
    gs.board[3][1] = Some(Piece::new(Color::White, Kind::King));
    gs.board[3][7] = Some(Piece::new(Color::Black, Kind::Rook));
    gs.board[3][5] = Some(Piece::new(Color::White, Kind::Pawn));
    gs.board[1][6] = Some(Piece::new(Color::Black, Kind::Pawn));
    gs.white_to_move = false;

    let double_push = find_move(&gs, (1, 6), (3, 6)).unwrap();
    gs.apply(double_push);
    assert_eq!(gs.en_passant, Some((2, 6)));

    // Capturing en passant would clear row 3 and expose the white king to
    // the rook, so only the plain dama step onto the same square survives.
    // This works only because duplicate-collapsing happens *after* the
    // legality filter.
    let here: Vec<Move> = gs
        .legal_moves()
        .into_iter()
        .filter(|m| m.from == (3, 5) && m.to == (2, 6))
        .collect();
    assert_eq!(here.len(), 1);
    assert!(here[0].captured.is_none());
}

#[test]
fn black_en_passant_captures_a_white_double_push() {
    // Mirror of `en_passant_round_trip`: the black pawn takes towards the
    // bottom of the screen, so `dir` and the passed square are the other way
    // round. A white double push 6->4 sets the skipped square on row 5.
    let mut gs = empty_state();
    gs.white_to_move = true;
    gs.board[6][1] = Some(Piece::new(Color::White, Kind::Pawn));
    gs.board[4][0] = Some(Piece::new(Color::Black, Kind::Pawn));

    let double_push = find_move(&gs, (6, 1), (4, 1)).unwrap();
    gs.apply(double_push);
    assert_eq!(gs.en_passant, Some((5, 1)));

    let here: Vec<Move> = gs
        .legal_moves()
        .into_iter()
        .filter(|m| m.from == (4, 0) && m.to == (5, 1))
        .collect();
    assert_eq!(here.len(), 1, "black en passant capture missing");
    assert_eq!(
        here[0].captured.map(|(p, sq)| (p.color, sq)),
        Some((Color::White, (4, 1))),
        "victim is the pawn beside the capturer, not the landing square"
    );

    gs.apply(here[0]);
    assert!(gs.board[4][1].is_none(), "white pawn removed");
    assert_eq!(
        gs.board[5][1].map(|p| (p.color, p.kind)),
        Some((Color::Black, Kind::Pawn))
    );
}

#[test]
fn kings_start_absent() {
    let gs = GameState::new();
    assert!(gs.white_king.is_none());
    assert!(gs.black_king.is_none());
    assert!(!gs.is_in_check(Color::White));
    assert!(!gs.is_in_check(Color::Black));
}

#[test]
fn promotions_bookkeeping_is_per_color() {
    // Regression: original Python branched on the *other* player's
    // promotion count.
    let gs = GameState::new();
    assert_eq!(gs.promotion_count(Color::White), 0);
    assert_eq!(gs.promotion_count(Color::Black), 0);
}

#[test]
fn queen_can_move_after_promotion_through_choose() {
    // Build a state with a white pawn on row 1, col 0 and clear path.
    let mut gs = GameState::new();
    gs.board[1][0] = Some(Piece::new(Color::White, Kind::Pawn));
    gs.white_to_move = true;
    // Pre-seed one promotion so the next is "pick" and returns NeedsPromotionChoice.
    gs.white_promotions.push(((0, 7), Kind::Queen));

    let m = find_move(&gs, (1, 0), (0, 0)).unwrap();
    let outcome = gs.apply(m);
    assert!(matches!(outcome, Outcome::NeedsPromotionChoice { .. }));
    let outcome = gs.choose_promotion(Kind::Rook);
    assert!(matches!(outcome, Outcome::Continue { .. }));
    assert_eq!(gs.board[0][0].map(|p| p.kind), Some(Kind::Rook));
}

#[test]
fn undo_while_a_promotion_is_pending_rewinds_the_move() {
    let mut gs = empty_state();
    gs.board[1][0] = Some(Piece::new(Color::White, Kind::Pawn));
    gs.white_promotions.push(((0, 7), Kind::Queen));
    gs.white_to_move = true;

    let m = find_move(&gs, (1, 0), (0, 0)).unwrap();
    assert!(matches!(gs.apply(m), Outcome::NeedsPromotionChoice { .. }));

    assert!(gs.undo());
    assert!(gs.pending.is_none(), "the pending decision is dropped");
    assert_eq!(gs.move_count(), 0);
    assert_eq!(
        gs.board[1][0].map(|p| (p.color, p.kind)),
        Some((Color::White, Kind::Pawn))
    );
    assert_eq!(gs.board[0][0], None);
}

#[test]
fn continue_outcome_carries_the_legal_moves() {
    let mut gs = GameState::new();
    let m = gs.legal_moves()[0];
    let Outcome::Continue { legal } = gs.apply(m) else {
        panic!("expected Continue");
    };
    assert_eq!(legal, gs.legal_moves());
}

#[test]
fn promotion_to_king_registers_and_undo_clears_it() {
    // Empty board: on the opening position the black rook on (0, 1)
    // attacks the promotion square, and a King may not appear in check.
    let mut gs = empty_state();
    gs.board[1][0] = Some(Piece::new(Color::White, Kind::Pawn));
    // Seed one promotion so the next one asks the player.
    gs.white_promotions.push(((0, 7), Kind::Queen));
    gs.white_to_move = true;

    let m = find_move(&gs, (1, 0), (0, 0)).unwrap();
    assert!(matches!(gs.apply(m), Outcome::NeedsPromotionChoice { .. }));
    assert_eq!(gs.king_of(Color::White), None);

    let _ = gs.choose_promotion(Kind::King);
    assert_eq!(gs.king_of(Color::White), Some((0, 0)));
    assert_eq!(
        gs.board[0][0].map(|p| (p.color, p.kind)),
        Some((Color::White, Kind::King))
    );

    assert!(gs.undo());
    assert_eq!(gs.king_of(Color::White), None);
    assert_eq!(
        gs.board[1][0].map(|p| (p.color, p.kind)),
        Some((Color::White, Kind::Pawn))
    );
    assert_eq!(gs.board[0][0], None);
}

/// A king must never be capturable: `legal_moves` drops every capture of a
/// King so the `white_king`/`black_king` pointers can never go stale.
#[test]
fn king_cannot_be_captured() {
    let mut gs = empty_state();
    gs.board[0][2] = Some(Piece::new(Color::White, Kind::King));
    gs.white_king = Some((0, 2));
    gs.board[0][3] = Some(Piece::new(Color::Black, Kind::Rook));
    gs.white_to_move = false;

    let captures_king = |m: &Move| m.captured.map(|(p, _)| p.kind) == Some(Kind::King);
    assert!(
        gs.legal_moves().iter().all(|m| !captures_king(m)),
        "no legal move may capture a king"
    );
}

/// Placing an opponent's king on a square our pieces attack would put it
/// in check the moment it appears. Such pawns must not be offered.
#[test]
fn king_placement_never_offers_an_attacked_pawn() {
    let mut gs = empty_state();
    gs.board[1][2] = Some(Piece::new(Color::White, Kind::Pawn));
    gs.board[3][0] = Some(Piece::new(Color::Black, Kind::Pawn));
    gs.board[6][0] = Some(Piece::new(Color::Black, Kind::Pawn));
    gs.board[3][7] = Some(Piece::new(Color::White, Kind::Rook));
    gs.white_to_move = true;

    let m = find_move(&gs, (1, 2), (0, 2)).unwrap();
    let Outcome::NeedsKingPlacement { candidates, .. } = gs.apply(m) else {
        panic!("first promotion should ask where to place the black king");
    };
    assert!(
        !candidates.contains(&(3, 0)),
        "square (3, 0) is attacked by the white rook, candidates: {candidates:?}"
    );
    assert!(
        candidates.contains(&(6, 0)),
        "the safe black pawn must stay on offer, candidates: {candidates:?}"
    );
}

/// Review repro: a King promoted onto a square the enemy rook attacks
/// must not be offered, because the enemy could capture it.
#[test]
fn promotion_choice_omits_king_on_an_attacked_square() {
    let mut gs = empty_state();
    gs.board[1][2] = Some(Piece::new(Color::White, Kind::Pawn));
    gs.board[0][5] = Some(Piece::new(Color::Black, Kind::Rook));
    gs.white_promotions.push(((7, 0), Kind::Queen));
    gs.white_to_move = true;

    let m = find_move(&gs, (1, 2), (0, 2)).unwrap();
    assert!(matches!(gs.apply(m), Outcome::NeedsPromotionChoice { .. }));
    assert_eq!(
        gs.promotion_choices((0, 2)),
        vec![Kind::Queen, Kind::Rook, Kind::Knight]
    );
}

#[test]
#[should_panic(expected = "invalid promotion choice")]
fn promotion_into_check_cannot_be_chosen() {
    let mut gs = empty_state();
    gs.board[1][2] = Some(Piece::new(Color::White, Kind::Pawn));
    gs.board[0][5] = Some(Piece::new(Color::Black, Kind::Rook));
    gs.white_promotions.push(((7, 0), Kind::Queen));
    gs.white_to_move = true;

    let m = find_move(&gs, (1, 2), (0, 2)).unwrap();
    assert!(matches!(gs.apply(m), Outcome::NeedsPromotionChoice { .. }));
    let _ = gs.choose_promotion(Kind::King);
}

#[test]
#[should_panic(expected = "king in check")]
fn place_king_rejects_an_attacked_square() {
    let mut gs = empty_state();
    gs.board[3][0] = Some(Piece::new(Color::Black, Kind::Pawn));
    gs.board[3][7] = Some(Piece::new(Color::White, Kind::Rook));
    gs.pending = Some(Pending::KingPlacement {
        placing_color: Color::Black,
    });
    gs.place_king((3, 0));
}

#[test]
#[should_panic(expected = "second king")]
fn promotion_to_a_second_king_is_rejected() {
    let mut gs = GameState::new();
    gs.board[1][0] = Some(Piece::new(Color::White, Kind::Pawn));
    gs.white_promotions.push(((0, 7), Kind::Queen));
    gs.white_king = Some((7, 7));
    gs.board[7][7] = Some(Piece::new(Color::White, Kind::King));
    gs.white_to_move = true;

    let m = find_move(&gs, (1, 0), (0, 0)).unwrap();
    assert!(matches!(gs.apply(m), Outcome::NeedsPromotionChoice { .. }));
    let _ = gs.choose_promotion(Kind::King);
}

#[test]
fn first_promotion_requests_king_placement_when_enemy_has_none() {
    let mut gs = GameState::new();
    gs.board[1][0] = Some(Piece::new(Color::White, Kind::Pawn));
    gs.white_to_move = true;

    let m = find_move(&gs, (1, 0), (0, 0)).unwrap();
    let outcome = gs.apply(m);
    assert!(matches!(
        outcome,
        Outcome::NeedsKingPlacement {
            placing_color: Color::Black,
            ..
        }
    ));
    assert_eq!(gs.board[0][0].map(|p| p.kind), Some(Kind::Queen));
    assert_eq!(gs.king_of(Color::Black), None);
}

#[test]
fn placing_a_candidate_pawn_creates_the_enemy_king() {
    let mut gs = GameState::new();
    gs.board[1][0] = Some(Piece::new(Color::White, Kind::Pawn));
    gs.white_to_move = true;

    let m = find_move(&gs, (1, 0), (0, 0)).unwrap();
    let Outcome::NeedsKingPlacement { candidates, .. } = gs.apply(m) else {
        panic!("first promotion should request a king placement");
    };
    let square = candidates[0];
    let _ = gs.place_king(square);

    assert_eq!(gs.king_of(Color::Black), Some(square));
    assert_eq!(
        gs.board[square.0][square.1].map(|p| (p.color, p.kind)),
        Some((Color::Black, Kind::King))
    );

    assert!(gs.undo());
    assert_eq!(gs.king_of(Color::Black), None);
    assert_eq!(
        gs.board[square.0][square.1].map(|p| (p.color, p.kind)),
        Some((Color::Black, Kind::Pawn))
    );
}

#[test]
fn first_promotion_skips_king_placement_when_enemy_already_has_one() {
    let mut gs = GameState::new();
    gs.board[1][0] = Some(Piece::new(Color::White, Kind::Pawn));
    gs.board[3][7] = Some(Piece::new(Color::Black, Kind::King));
    gs.black_king = Some((3, 7));
    gs.white_to_move = true;

    let m = find_move(&gs, (1, 0), (0, 0)).unwrap();
    let outcome = gs.apply(m);
    assert!(!matches!(outcome, Outcome::NeedsKingPlacement { .. }));

    assert_eq!(gs.king_of(Color::Black), Some((3, 7)));
    let black_kings = gs
        .board
        .iter()
        .flatten()
        .flatten()
        .filter(|p| p.color == Color::Black && p.kind == Kind::King)
        .count();
    assert_eq!(black_kings, 1);
}

#[test]
fn check_detection_respects_blockers() {
    let mut gs = empty_state();
    gs.board[0][7] = Some(Piece::new(Color::Black, Kind::Rook));
    gs.board[7][7] = Some(Piece::new(Color::White, Kind::King));
    gs.white_king = Some((7, 7));

    assert!(gs.is_in_check(Color::White));
    assert!(!gs.is_in_check(Color::Black));

    gs.board[3][7] = Some(Piece::new(Color::White, Kind::Pawn));
    assert!(!gs.is_in_check(Color::White));
}

#[test]
fn detects_checkmate() {
    let mut gs = empty_state();
    gs.board[0][0] = Some(Piece::new(Color::Black, Kind::King));
    gs.black_king = Some((0, 0));
    gs.board[1][1] = Some(Piece::new(Color::White, Kind::Queen));
    gs.board[2][2] = Some(Piece::new(Color::White, Kind::King));
    gs.white_king = Some((2, 2));
    gs.white_to_move = false;

    assert!(gs.is_in_check(Color::Black));
    assert!(!gs.is_in_check(Color::White));
    assert!(gs.legal_moves().is_empty());
    assert_eq!(
        gs.check_terminal(),
        Outcome::Checkmate {
            winner: Color::White
        }
    );
}

#[test]
fn detects_dama_jump_check() {
    let mut gs = empty_state();
    gs.board[4][4] = Some(Piece::new(Color::White, Kind::King));
    gs.white_king = Some((4, 4));
    gs.board[3][3] = Some(Piece::new(Color::Black, Kind::Rook));
    gs.white_to_move = false;

    assert!(gs.is_in_check(Color::White));

    // The jump needs an empty landing square just beyond the king.
    gs.board[5][5] = Some(Piece::new(Color::Black, Kind::Pawn));
    assert!(!gs.is_in_check(Color::White));

    // Same geometry from the other side: a white piece below the black
    // king jumps upward over it.
    let mut gs = empty_state();
    gs.board[4][4] = Some(Piece::new(Color::Black, Kind::King));
    gs.black_king = Some((4, 4));
    gs.board[5][3] = Some(Piece::new(Color::White, Kind::Rook));
    assert!(gs.is_in_check(Color::Black));
}

#[test]
fn undo_moves_rewinds_two_plies() {
    let mut gs = GameState::new();
    let first = gs.legal_moves()[0];
    gs.apply(first);
    let after_one = gs.clone();

    let second = gs.legal_moves()[0];
    gs.apply(second);
    let third = gs.legal_moves()[0];
    gs.apply(third);

    assert_eq!(gs.undo_moves(2), 2);
    assert_eq!(gs.move_count(), 1);
    assert_eq!(gs.board, after_one.board);
    assert_eq!(gs.side_to_move(), after_one.side_to_move());
    assert_eq!(gs.en_passant, after_one.en_passant);
}

#[test]
fn undo_moves_rewinds_a_promotion_and_its_placement_together() {
    let mut gs = GameState::new();
    gs.board[1][0] = Some(Piece::new(Color::White, Kind::Pawn));
    gs.white_to_move = true;
    let before = gs.clone();

    let m = find_move(&gs, (1, 0), (0, 0)).unwrap();
    let Outcome::NeedsKingPlacement { candidates, .. } = gs.apply(m) else {
        panic!("first promotion should request a king placement");
    };
    let _ = gs.place_king(candidates[0]);
    assert_eq!(gs.move_count(), 1);

    assert_eq!(gs.undo_moves(1), 1);
    assert_eq!(gs.move_count(), 0);
    assert_eq!(gs.board, before.board);
    assert_eq!(gs.side_to_move(), before.side_to_move());
    assert_eq!(gs.king_of(Color::Black), None);
    assert_eq!(gs.promotion_count(Color::White), 0);
}

#[test]
fn move_count_ignores_king_placement() {
    let mut gs = GameState::new();
    gs.board[1][0] = Some(Piece::new(Color::White, Kind::Pawn));
    let m = find_move(&gs, (1, 0), (0, 0)).unwrap();
    let Outcome::NeedsKingPlacement { candidates, .. } = gs.apply(m) else {
        panic!("first promotion should request a king placement");
    };
    assert_eq!(gs.move_count(), 1, "the promotion is the only move");
    gs.place_king(candidates[0]);
    assert_eq!(gs.move_count(), 1, "a king placement is not a move");
}

#[test]
fn undo_after_king_placement_undoes_the_promotion() {
    let mut gs = GameState::new();
    gs.board[1][0] = Some(Piece::new(Color::White, Kind::Pawn));
    let before = gs.clone();
    let m = find_move(&gs, (1, 0), (0, 0)).unwrap();
    let Outcome::NeedsKingPlacement { candidates, .. } = gs.apply(m) else {
        panic!("first promotion should request a king placement");
    };
    gs.place_king(candidates[0]);
    assert!(gs.king_of(Color::Black).is_some());

    assert!(gs.undo());
    assert_eq!(gs.board, before.board);
    assert_eq!(gs.side_to_move(), before.side_to_move());
    assert_eq!(gs.king_of(Color::Black), None, "no stranded kingless side");
    assert_eq!(gs.promotion_count(Color::White), 0);
    assert_eq!(gs.move_count(), 0);
}

#[test]
#[should_panic(expected = "wrong side")]
fn apply_rejects_a_move_from_the_wrong_side() {
    let mut gs = GameState::new();
    let m = gs.legal_moves()[0];
    gs.white_to_move = !gs.white_to_move;
    gs.apply(m);
}

#[test]
#[should_panic(expected = "illegal move")]
fn apply_rejects_an_illegal_move() {
    let mut gs = GameState::new();
    let m = gs.legal_moves()[0];
    gs.apply(Move {
        from: m.from,
        to: (4, 4),
        piece: m.piece,
        captured: None,
        is_promotion: false,
    });
}

#[test]
#[should_panic(expected = "decision is pending")]
fn apply_rejects_a_move_while_a_decision_is_pending() {
    let mut gs = GameState::new();
    gs.board[1][0] = Some(Piece::new(Color::White, Kind::Pawn));
    let promotion = find_move(&gs, (1, 0), (0, 0)).unwrap();
    assert!(matches!(
        gs.apply(promotion),
        Outcome::NeedsKingPlacement { .. }
    ));
    let next = gs.legal_moves()[0];
    gs.apply(next);
}

#[test]
fn third_promotion_is_an_automatic_bishop() {
    let mut gs = empty_state();
    gs.board[1][0] = Some(Piece::new(Color::White, Kind::Pawn));
    gs.board[7][7] = Some(Piece::new(Color::Black, Kind::King));
    gs.black_king = Some((7, 7));
    gs.white_to_move = true;
    // Two earlier promotions put the count on the even, auto-Bishop branch.
    gs.white_promotions.push(((0, 6), Kind::Queen));
    gs.white_promotions.push(((0, 7), Kind::Queen));

    let m = find_move(&gs, (1, 0), (0, 0)).unwrap();
    assert!(matches!(gs.apply(m), Outcome::Continue { .. }));
    assert_eq!(
        gs.board[0][0].map(|p| (p.color, p.kind)),
        Some((Color::White, Kind::Bishop))
    );
}

#[test]
fn stalemate_is_reported_when_the_side_to_move_has_no_legal_moves() {
    let mut gs = empty_state();
    gs.board[0][0] = Some(Piece::new(Color::Black, Kind::King));
    gs.black_king = Some((0, 0));
    gs.board[2][1] = Some(Piece::new(Color::White, Kind::King));
    gs.white_king = Some((2, 1));
    gs.board[4][3] = Some(Piece::new(Color::White, Kind::Knight));
    gs.white_to_move = true;

    // The knight hop to (2,2) covers the last escape square without checking.
    let m = find_move(&gs, (4, 3), (2, 2)).unwrap();
    assert_eq!(gs.apply(m), Outcome::Stalemate);
    assert!(!gs.is_in_check(Color::Black), "stalemate is not check");
}

#[test]
fn a_pawn_can_promote_by_a_dama_jump() {
    let mut gs = empty_state();
    gs.board[2][1] = Some(Piece::new(Color::White, Kind::Pawn));
    gs.board[1][2] = Some(Piece::new(Color::Black, Kind::Rook));
    gs.board[7][7] = Some(Piece::new(Color::Black, Kind::King));
    gs.black_king = Some((7, 7));
    gs.white_to_move = true;

    let m = find_move(&gs, (2, 1), (0, 3)).unwrap();
    assert!(m.is_promotion, "landing on row 0 is a promotion");
    assert_eq!(
        m.captured.map(|(p, sq)| (p.kind, sq)),
        Some((Kind::Rook, (1, 2)))
    );
    assert!(matches!(gs.apply(m), Outcome::Continue { .. }));
    assert_eq!(
        gs.board[0][3].map(|p| (p.color, p.kind)),
        Some((Color::White, Kind::Queen)),
        "first promotion auto-queens"
    );
    assert!(gs.board[1][2].is_none(), "the jumped rook is removed");
}

#[test]
fn first_promotion_without_an_enemy_pawn_uses_an_empty_square() {
    // #14: with no enemy pawn left, the new king still enters — on a safe
    // empty square — so neither side can end up permanently kingless.
    let mut gs = empty_state();
    gs.board[1][0] = Some(Piece::new(Color::White, Kind::Pawn));
    gs.board[7][7] = Some(Piece::new(Color::Black, Kind::Rook));
    gs.white_to_move = true;

    let m = find_move(&gs, (1, 0), (0, 0)).unwrap();
    let Outcome::NeedsKingPlacement { candidates, .. } = gs.apply(m) else {
        panic!("first promotion must still place the black king");
    };
    assert!(!candidates.is_empty(), "some empty square must be safe");
    let square = candidates[0];
    assert!(gs.board[square.0][square.1].is_none(), "no pawn to convert");
    assert_eq!(gs.promotion_count(Color::White), 1);

    let _ = gs.place_king(square);
    assert_eq!(gs.king_of(Color::Black), Some(square));

    assert!(gs.undo());
    assert_eq!(gs.king_of(Color::Black), None);
    assert!(
        gs.board[square.0][square.1].is_none(),
        "undoing an empty-square placement leaves no pawn behind"
    );
}

#[test]
#[should_panic(expected = "unoffered square")]
fn place_king_rejects_an_empty_square_when_a_pawn_is_available() {
    let mut gs = empty_state();
    gs.board[3][0] = Some(Piece::new(Color::Black, Kind::Pawn));
    gs.pending = Some(Pending::KingPlacement {
        placing_color: Color::Black,
    });
    gs.place_king((0, 0));
}

/// A game with kings on (0, 0) and (7, 7) and nothing else.
fn kings_only_state(to_move: Color) -> GameState {
    let mut board = [[None; 8]; 8];
    board[0][0] = Some(Piece::new(Color::Black, Kind::King));
    board[7][7] = Some(Piece::new(Color::White, Kind::King));
    GameState::from_board(board, to_move)
}

#[test]
fn king_versus_king_is_an_insufficient_material_draw() {
    let mut gs = kings_only_state(Color::White);
    let m = find_move(&gs, (7, 7), (6, 7)).unwrap();
    assert_eq!(
        gs.apply(m),
        Outcome::Draw {
            reason: DrawReason::InsufficientMaterial
        }
    );
}

#[test]
fn king_and_bishop_versus_king_is_dead_but_opposite_bishops_are_not() {
    // Same-coloured bishops: (7, 0) and (5, 2) both sit on odd-sum squares.
    let mut board = [[None; 8]; 8];
    board[0][0] = Some(Piece::new(Color::Black, Kind::King));
    board[7][7] = Some(Piece::new(Color::White, Kind::King));
    board[7][0] = Some(Piece::new(Color::White, Kind::Bishop));
    board[5][2] = Some(Piece::new(Color::Black, Kind::Bishop));
    let same = GameState::from_board(board, Color::White);
    assert_eq!(
        same.check_terminal(),
        Outcome::Draw {
            reason: DrawReason::InsufficientMaterial
        }
    );

    // A white bishop alone is also dead (K+B vs K).
    board[5][2] = None;
    let lone_bishop = GameState::from_board(board, Color::White);
    assert_eq!(
        lone_bishop.check_terminal(),
        Outcome::Draw {
            reason: DrawReason::InsufficientMaterial
        }
    );

    // Opposite-coloured bishops can still mate with help.
    board[5][3] = Some(Piece::new(Color::Black, Kind::Bishop));
    let opposite = GameState::from_board(board, Color::White);
    assert!(matches!(
        opposite.check_terminal(),
        Outcome::Continue { .. }
    ));
}

#[test]
fn threefold_repetition_ends_the_game() {
    let mut board = [[None; 8]; 8];
    board[0][0] = Some(Piece::new(Color::Black, Kind::King));
    board[0][1] = Some(Piece::new(Color::Black, Kind::Knight));
    board[7][7] = Some(Piece::new(Color::White, Kind::King));
    board[7][6] = Some(Piece::new(Color::White, Kind::Knight));
    let mut gs = GameState::from_board(board, Color::Black);

    let cycle = |gs: &mut GameState| {
        for (from, to) in [((0, 1), (2, 2)), ((7, 6), (5, 5)), ((2, 2), (0, 1))] {
            let mv = find_move(gs, from, to).unwrap();
            assert!(matches!(gs.apply(mv), Outcome::Continue { .. }));
        }
        let mv = find_move(gs, (5, 5), (7, 6)).unwrap();
        gs.apply(mv)
    };

    assert!(matches!(cycle(&mut gs), Outcome::Continue { .. }));
    assert_eq!(
        cycle(&mut gs),
        Outcome::Draw {
            reason: DrawReason::ThreefoldRepetition
        }
    );
}

#[test]
fn fifty_move_rule_needs_a_hundred_quiet_halfmoves() {
    let mut gs = kings_only_state(Color::White);
    gs.board[7][0] = Some(Piece::new(Color::White, Kind::Knight));
    gs.board[0][1] = Some(Piece::new(Color::Black, Kind::Knight));
    // Fabricated history: real quiet play on a nearly empty board would
    // repeat positions long before halfmove 100.
    let quiet = LogEntry::Move {
        mv: Move {
            from: (7, 7),
            to: (7, 6),
            piece: Piece::new(Color::White, Kind::King),
            captured: None,
            is_promotion: false,
        },
        promoted_to: None,
        prev_en_passant: None,
    };
    gs.history = vec![quiet.clone(); 100];
    assert_eq!(gs.halfmoves_since_progress(), 100);
    assert_eq!(
        gs.check_terminal(),
        Outcome::Draw {
            reason: DrawReason::FiftyMove
        }
    );

    gs.history.push(LogEntry::Move {
        mv: Move {
            from: (6, 0),
            to: (5, 0),
            piece: Piece::new(Color::White, Kind::Pawn),
            captured: None,
            is_promotion: false,
        },
        promoted_to: None,
        prev_en_passant: None,
    });
    assert_eq!(gs.halfmoves_since_progress(), 0, "a pawn move resets it");

    gs.history.push(quiet);
    assert_eq!(gs.halfmoves_since_progress(), 1);
    gs.history.push(LogEntry::Move {
        mv: Move {
            from: (5, 0),
            to: (4, 1),
            piece: Piece::new(Color::White, Kind::Pawn),
            captured: Some((Piece::new(Color::Black, Kind::Knight), (4, 1))),
            is_promotion: false,
        },
        promoted_to: None,
        prev_en_passant: None,
    });
    assert_eq!(gs.halfmoves_since_progress(), 0, "a capture resets it");
}
