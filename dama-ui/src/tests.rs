use super::*;
use dama_core::Piece;

/// A position whose only capture is a dama jump: the white knight on (3,3)
/// hops over the black rook on (2,2) and lands on the empty (1,1). No chess
/// move of the knight reaches (2,2), so the victim is only ever visible via
/// the jump.
fn dama_jump_state() -> GameState {
    let mut board = [[None; 8]; 8];
    board[3][3] = Some(Piece::new(Color::White, Kind::Knight));
    board[2][2] = Some(Piece::new(Color::Black, Kind::Rook));
    GameState::from_board(board, Color::White)
}

/// The same position with one square replaced.
fn with_piece(state: &GameState, square: Square, piece: Option<Piece>) -> GameState {
    let mut board = *state.board();
    board[square.0][square.1] = piece;
    GameState::from_board(board, state.side_to_move())
}

fn circle_centers(
    shapes: &[egui::Shape],
    predicate: impl Fn(&egui::epaint::CircleShape) -> bool,
) -> Vec<egui::Pos2> {
    shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Circle(c) if predicate(c) => Some(c.center),
            _ => None,
        })
        .collect()
}

/// Repaint the board headlessly and return `(shapes, square_origin, square_size)`.
fn paint_board(state: GameState, selected: Square) -> (Vec<egui::Shape>, egui::Pos2, f32) {
    let mut app = DamaApp::with_state(state);
    let legal = app.state.legal_moves();
    app.phase = Phase::Playing {
        selected: Some(selected),
        legal,
    };

    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 800.0),
        )),
        ..Default::default()
    };
    let output = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.draw_board(ui));
    });
    let shapes: Vec<egui::Shape> = output.shapes.into_iter().map(|s| s.shape).collect();

    // The 64 square backgrounds are the only square-on shapes painted, so
    // the panel's own (larger, also square) background is filtered out by
    // taking the smallest square size as the tile size.
    let board: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Rect(r) if (r.rect.width() - r.rect.height()).abs() < 0.01 => Some(r.rect),
            _ => None,
        })
        .collect();
    let sq = board
        .iter()
        .map(|r| r.width())
        .fold(f32::INFINITY, f32::min);
    let tiles: Vec<&egui::Rect> = board
        .iter()
        .filter(|r| (r.width() - sq).abs() < 0.01)
        .collect();
    assert!(tiles.len() >= 64, "expected at least the 64 board squares");
    let origin = egui::pos2(
        tiles.iter().map(|r| r.min.x).fold(f32::INFINITY, f32::min),
        tiles.iter().map(|r| r.min.y).fold(f32::INFINITY, f32::min),
    );
    (shapes, origin, sq)
}

fn center(origin: egui::Pos2, sq: f32, square: Square) -> egui::Pos2 {
    origin + egui::vec2((square.1 as f32 + 0.5) * sq, (square.0 as f32 + 0.5) * sq)
}

#[test]
fn dama_jump_reports_the_hopped_piece_as_the_capture() {
    let gs = dama_jump_state();
    let legal = gs.legal_moves();
    let (targets, captures) = selection_highlights(&legal, Some((3, 3)));

    assert!(targets.contains(&(1, 1)), "jump must land on (1,1)");
    assert_eq!(captures, vec![(2, 2)], "the rook on (2,2) is the victim");
    // Regression guard for the bug this test was written against: the
    // victim is not a destination, so occupancy-based detection missed it.
    assert!(!targets.contains(&(2, 2)));
}

#[test]
fn chess_capture_still_reports_the_destination() {
    // Knight hop (3,3) -> (1,2) onto a black pawn: victim == destination.
    let gs = with_piece(
        &dama_jump_state(),
        (1, 2),
        Some(Piece::new(Color::Black, Kind::Pawn)),
    );
    let legal = gs.legal_moves();
    let (targets, captures) = selection_highlights(&legal, Some((3, 3)));

    assert!(targets.contains(&(1, 2)));
    assert_eq!(captures.len(), 2, "one jump victim, one chess victim");
    assert!(captures.contains(&(2, 2)), "jump over the rook");
    assert!(captures.contains(&(1, 2)), "chess capture of the pawn");
}

#[test]
fn board_paints_a_ring_on_the_jumped_piece_and_a_dot_on_the_landing() {
    let (shapes, origin, sq) = paint_board(dama_jump_state(), (3, 3));
    let victim = center(origin, sq, (2, 2));
    let landing = center(origin, sq, (1, 1));

    let rings = circle_centers(&shapes, |c| {
        c.stroke.width > 0.0 && (c.center - victim).length() < 1.0
    });
    assert_eq!(rings.len(), 1, "the hopped rook must be circled");
    assert!(
        (rings[0] - victim).length() < 1.0,
        "ring must be centred on the jumped piece"
    );

    let dots = circle_centers(&shapes, |c| {
        c.stroke.width == 0.0 && c.radius < sq * 0.3 && (c.center - landing).length() < 1.0
    });
    assert_eq!(dots.len(), 1, "the landing square must show a move dot");
}

#[test]
fn board_paints_a_ring_on_a_chess_capture_destination() {
    // A plain knight move with a victim standing on the destination:
    // (3,3) -> (1,2) captures a black pawn on (1,2).
    let gs = with_piece(
        &dama_jump_state(),
        (1, 2),
        Some(Piece::new(Color::Black, Kind::Pawn)),
    );
    let (shapes, origin, sq) = paint_board(gs, (3, 3));
    let destination = center(origin, sq, (1, 2));

    let rings = circle_centers(&shapes, |c| {
        c.stroke.width > 0.0 && (c.center - destination).length() < 1.0
    });
    assert_eq!(rings.len(), 1, "chess capture destination must be circled");
}

/// Make a move the way the UI does: click the piece, then the target.
fn click_moves(app: &mut DamaApp, from: Square, to: Square) {
    app.handle_click(from);
    app.handle_click(to);
}

/// A position where White can take en passant onto the empty (2,2): the
/// white pawn walks up to row 3, then Black double-pushes beside it.
fn en_passant_ready() -> DamaApp {
    let mut app = DamaApp::with_state(GameState::new());
    click_moves(&mut app, (6, 1), (4, 1)); // white double push
    click_moves(&mut app, (2, 3), (3, 3)); // black steps out
    click_moves(&mut app, (4, 1), (3, 1)); // white pawn to row 3
    click_moves(&mut app, (1, 2), (3, 2)); // black double push -> ep (2,2)
    assert_eq!(app.state.en_passant(), Some((2, 2)));
    app
}

fn assert_en_passant_taken(app: &DamaApp) {
    assert!(
        app.state.board()[3][2].is_none(),
        "the passed pawn must be removed"
    );
    assert_eq!(
        app.state.board()[2][2].map(|p| (p.color, p.kind)),
        Some((Color::White, Kind::Pawn)),
        "the capturer lands on the skipped square"
    );
    assert_eq!(app.state.move_count(), 5);
}

#[test]
fn en_passant_plays_by_clicking_the_landing_square() {
    let mut app = en_passant_ready();
    click_moves(&mut app, (3, 1), (2, 2));
    assert_en_passant_taken(&app);
}

#[test]
fn en_passant_plays_by_clicking_the_captured_pawn() {
    let mut app = en_passant_ready();
    click_moves(&mut app, (3, 1), (3, 2));
    assert_en_passant_taken(&app);
}

#[test]
fn dama_jump_plays_by_clicking_the_jumped_piece() {
    let mut app = DamaApp::with_state(dama_jump_state());
    click_moves(&mut app, (3, 3), (2, 2));
    assert!(
        app.state.board()[2][2].is_none(),
        "the rook must be removed"
    );
    assert_eq!(
        app.state.board()[1][1].map(|p| p.kind),
        Some(Kind::Knight),
        "the jump still lands beyond the victim"
    );
}

#[test]
fn key_repeat_does_not_fire_a_shortcut_twice() {
    let ctx = egui::Context::default();
    let press = |repeat: bool| egui::Event::Key {
        key: egui::Key::Z,
        physical_key: None,
        pressed: true,
        repeat,
        modifiers: egui::Modifiers::NONE,
    };
    let mut hits = Vec::new();
    for repeat in [false, true] {
        let input = egui::RawInput {
            events: vec![press(repeat)],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            hits.push(ctx.input(|i| pressed_once(i, egui::Key::Z)))
        });
    }
    assert_eq!(hits, vec![true, false], "a held key must fire once");
}

fn selected(app: &DamaApp) -> Option<Square> {
    match &app.phase {
        Phase::Playing { selected, .. } => *selected,
        _ => panic!("expected the playing phase"),
    }
}

#[test]
fn clicking_the_selected_piece_toggles_it_off() {
    let mut app = DamaApp::with_state(GameState::new());
    app.handle_click((6, 1));
    assert_eq!(selected(&app), Some((6, 1)));
    app.handle_click((6, 1));
    assert_eq!(selected(&app), None, "second click deselects");
}

#[test]
fn square_names_read_like_a_chess_board() {
    assert_eq!(square_name((0, 0)), "a8");
    assert_eq!(square_name((7, 7)), "h1");
    assert_eq!(square_name((6, 1)), "b2");
}

#[test]
fn undo_works_while_a_king_placement_is_pending() {
    let mut board = *GameState::new().board();
    board[1][0] = Some(Piece::new(Color::White, Kind::Pawn));
    let mut app = DamaApp::with_state(GameState::from_board(board, Color::White));
    app.enter_playing();

    click_moves(&mut app, (1, 0), (0, 0));
    assert!(
        matches!(app.phase, Phase::KingPlacement { .. }),
        "the first promotion asks for the opponent's king"
    );

    app.undo();
    assert!(matches!(app.phase, Phase::Playing { .. }));
    assert_eq!(app.state.move_count(), 0);
    assert_eq!(
        app.state.board()[1][0].map(|p| (p.color, p.kind)),
        Some((Color::White, Kind::Pawn)),
        "the promoting pawn is back"
    );
    assert_eq!(app.state.king_of(Color::Black), None);
}

#[test]
fn game_over_phase_still_answers_undo_and_reset() {
    let mut app = DamaApp::with_state(GameState::new());
    click_moves(&mut app, (6, 1), (4, 1));
    assert_eq!(app.state.move_count(), 1);

    app.phase = Phase::GameOver {
        title: "Stalemate",
        message: "Draw — no legal moves".into(),
    };
    app.undo();
    assert_eq!(app.state.move_count(), 0);
    assert!(matches!(app.phase, Phase::Playing { .. }));

    click_moves(&mut app, (6, 1), (4, 1));
    app.phase = Phase::GameOver {
        title: "Checkmate",
        message: "White wins".into(),
    };
    app.reset();
    assert_eq!(app.state.move_count(), 0);
    assert!(matches!(app.phase, Phase::Playing { .. }));
}

/// Draw only the status bar and return the text it painted.
fn status_text(app: &mut DamaApp) -> String {
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 200.0),
        )),
        ..Default::default()
    };
    let output = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.draw_status(ui));
    });
    output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn status_bar_reports_game_over_instead_of_the_turn() {
    let mut app = DamaApp::with_state(GameState::new());
    app.phase = Phase::GameOver {
        title: "Checkmate",
        message: "White wins".into(),
    };
    let text = status_text(&mut app);
    assert!(text.contains("Game over"), "{text}");
    assert!(text.contains("White wins"), "{text}");
    assert!(!text.contains("to move"), "{text}");
}

#[test]
fn king_placement_status_offers_take_back() {
    let mut app = DamaApp::with_state(GameState::new());
    app.phase = Phase::KingPlacement {
        placing_color: Color::Black,
        candidates: vec![(1, 1)],
    };
    let text = status_text(&mut app);
    assert!(text.contains("Take back move"), "{text}");
    assert!(text.contains("Z also takes it back"), "{text}");
}

#[test]
fn a_drawn_position_ends_in_a_draw_dialog() {
    let mut board = [[None; 8]; 8];
    board[0][0] = Some(Piece::new(Color::Black, Kind::King));
    board[7][7] = Some(Piece::new(Color::White, Kind::King));
    let mut app = DamaApp::with_state(GameState::from_board(board, Color::White));
    click_moves(&mut app, (7, 7), (6, 7));

    match &app.phase {
        Phase::GameOver { title, message } => {
            assert_eq!(*title, "Draw");
            assert!(message.contains("insufficient material"), "{message}");
        }
        _ => panic!("expected a GameOver phase"),
    }
}
