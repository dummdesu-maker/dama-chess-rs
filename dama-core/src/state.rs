//! Game state: board, turn, history, and the two interactive outcomes
//! (`NeedsPromotionChoice` / `NeedsKingPlacement`).
//!
//! Key departure from the Python original:
//!   * `dama_take_possible` is gone — the captured piece lives in the `Move`.
//!   * Pins are no longer a generator parameter; `legal_moves` generates every
//!     candidate and simulates it, so the "pinned piece can still dama-move"
//!     bug is fixed as a side effect.
//!   * Promotion branches on the *promoting* player's promotion count, not
//!     the opponent's (which was a copy-paste bug in the Python).

use crate::moves::{Move, Square};
use crate::piece::{Color, Kind, Piece};

pub type Board = [[Option<Piece>; 8]; 8];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Continue {
        legal: Vec<Move>,
    },
    NeedsPromotionChoice {
        square: Square,
        color: Color,
    },
    NeedsKingPlacement {
        placing_color: Color,
        candidates: Vec<Square>,
    },
    Checkmate {
        winner: Color,
    },
    Stalemate,
    Draw {
        reason: DrawReason,
    },
}

/// Why a game ended in a draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawReason {
    /// 50 moves by each side without a pawn move or a capture.
    FiftyMove,
    /// The same position occurred three times.
    ThreefoldRepetition,
    /// Neither side has enough material to deliver mate.
    InsufficientMaterial,
}

#[derive(Clone, Debug)]
enum Pending {
    Promotion { square: Square },
    KingPlacement { placing_color: Color },
}

#[derive(Clone, Debug)]
enum LogEntry {
    Move {
        mv: Move,
        promoted_to: Option<Kind>,
        prev_en_passant: Option<Square>,
    },
    KingPlacement {
        color: Color,
        square: Square,
        from_pawn: bool,
    },
}

#[derive(Clone, Debug)]
pub struct GameState {
    pub(crate) board: Board,
    pub(crate) white_to_move: bool,
    pub(crate) white_king: Option<Square>,
    pub(crate) black_king: Option<Square>,
    pub(crate) en_passant: Option<Square>,
    history: Vec<LogEntry>,
    pending: Option<Pending>,
    white_promotions: Vec<(Square, Kind)>,
    black_promotions: Vec<(Square, Kind)>,
}

impl GameState {
    // ---------- construction ----------

    pub fn new() -> Self {
        let mut board: Board = [[None; 8]; 8];
        let b = |k| Some(Piece::new(Color::Black, k));
        let w = |k| Some(Piece::new(Color::White, k));

        // Black back rank (row 0, rank 8): bR b8, bN d8, bN f8, bR h8
        board[0][1] = b(Kind::Rook);
        board[0][3] = b(Kind::Knight);
        board[0][5] = b(Kind::Knight);
        board[0][7] = b(Kind::Rook);

        // Black pawns: rows 1 and 2 on dark squares only.
        for &c in &[0, 2, 4, 6] {
            board[1][c] = b(Kind::Pawn);
        }
        for &c in &[1, 3, 5, 7] {
            board[2][c] = b(Kind::Pawn);
        }

        // White pawns: rows 5 and 6 on dark squares only.
        for &c in &[0, 2, 4, 6] {
            board[5][c] = w(Kind::Pawn);
        }
        for &c in &[1, 3, 5, 7] {
            board[6][c] = w(Kind::Pawn);
        }

        // White back rank (row 7, rank 1): wR a1, wN c1, wN e1, wR g1
        board[7][0] = w(Kind::Rook);
        board[7][2] = w(Kind::Knight);
        board[7][4] = w(Kind::Knight);
        board[7][6] = w(Kind::Rook);

        Self {
            board,
            white_to_move: true,
            white_king: None,
            black_king: None,
            en_passant: None,
            history: Vec::new(),
            pending: None,
            white_promotions: Vec::new(),
            black_promotions: Vec::new(),
        }
    }

    /// Build a position directly from a board: no history, no pending
    /// decision, `to_move` to play. The board is trusted — it must already be
    /// a legal position (at most one king per side, no pawns on the back
    /// ranks); this constructor validates nothing.
    pub fn from_board(board: Board, to_move: Color) -> Self {
        let mut state = Self {
            board,
            white_to_move: to_move == Color::White,
            white_king: None,
            black_king: None,
            en_passant: None,
            history: Vec::new(),
            pending: None,
            white_promotions: Vec::new(),
            black_promotions: Vec::new(),
        };
        for (r, row) in state.board.iter().enumerate() {
            for (c, square) in row.iter().enumerate() {
                if let Some(p) = square {
                    if p.kind == Kind::King {
                        match p.color {
                            Color::White => state.white_king = Some((r, c)),
                            Color::Black => state.black_king = Some((r, c)),
                        }
                    }
                }
            }
        }
        state
    }

    // ---------- read-only accessors ----------

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn en_passant(&self) -> Option<Square> {
        self.en_passant
    }

    pub fn side_to_move(&self) -> Color {
        if self.white_to_move {
            Color::White
        } else {
            Color::Black
        }
    }

    pub fn king_of(&self, color: Color) -> Option<Square> {
        match color {
            Color::White => self.white_king,
            Color::Black => self.black_king,
        }
    }

    /// True if `color` has a tracked king and it is currently attacked.
    pub fn is_in_check(&self, color: Color) -> bool {
        self.king_is_attacked(color)
    }

    pub fn promotion_count(&self, color: Color) -> usize {
        match color {
            Color::White => self.white_promotions.len(),
            Color::Black => self.black_promotions.len(),
        }
    }

    /// Number of played moves; king-placement side effects do not count.
    pub fn move_count(&self) -> usize {
        self.history
            .iter()
            .filter(|e| matches!(e, LogEntry::Move { .. }))
            .count()
    }

    /// Kinds offered for a pending promotion on `square`: the standard picks,
    /// plus King when the player has none and the square is not attacked.
    pub fn promotion_choices(&self, square: Square) -> Vec<Kind> {
        let color = self.board[square.0][square.1]
            .expect("promotion square must be occupied")
            .color;
        let mut kinds = vec![Kind::Queen, Kind::Rook, Kind::Knight];
        if self.king_of(color).is_none() && !self.would_be_in_check(color, square) {
            kinds.push(Kind::King);
        }
        kinds
    }

    // ---------- move generation ----------

    pub fn legal_moves(&self) -> Vec<Move> {
        let mut candidates = Vec::new();
        self.generate_all(&mut candidates);

        // Simulate-filter: a move is legal iff the mover's own king
        // is not in check after it. Handles pins, en passant pins,
        // dama-move pins, and the "king walks into check" case uniformly.
        let legal: Vec<Move> = candidates
            .into_iter()
            // A king is checkmated, never captured; taking one would leave the
            // `white_king`/`black_king` pointer stale.
            .filter(|mv| mv.captured.map(|(p, _)| p.kind) != Some(Kind::King))
            .filter(|mv| !self.simulate(*mv).king_is_attacked(mv.piece.color))
            .collect();

        // A pawn's en-passant capture and its plain dama diagonal step can
        // share the same from/to because the en-passant square is empty by
        // definition. The capture lands on the same square and additionally
        // removes an enemy pawn, so it strictly dominates; keep only it.
        // This runs *after* the legality filter, so a pinned en-passant
        // capture cannot shadow a legal non-capturing step.
        // Sorting by captured.is_none() puts the capture variant first for a
        // shared from/to, and dedup_by_key keeps the first of each run.
        let mut unique = legal;
        unique.sort_unstable_by_key(|mv| (mv.from, mv.to, mv.captured.is_none()));
        unique.dedup_by_key(|mv| (mv.from, mv.to));
        unique
    }

    fn generate_all(&self, moves: &mut Vec<Move>) {
        let side = self.side_to_move();
        for r in 0..8 {
            for c in 0..8 {
                if let Some(p) = self.board[r][c] {
                    if p.color == side {
                        self.generate_piece(r, c, p, moves);
                    }
                }
            }
        }
    }

    fn generate_piece(&self, r: usize, c: usize, p: Piece, moves: &mut Vec<Move>) {
        // Every piece has dama (checker-style) movement — that's the mashup.
        // The one-step dama move is skipped for Bishop/Queen/King because
        // their own generator already emits it.
        self.generate_dama_jump(r, c, p, moves);
        match p.kind {
            Kind::Pawn => {
                self.generate_dama_step(r, c, p, moves);
                self.generate_pawn(r, c, p, moves);
            }
            Kind::Knight => {
                self.generate_dama_step(r, c, p, moves);
                self.generate_knight(r, c, p, moves);
            }
            Kind::Bishop => self.generate_bishop(r, c, p, moves),
            Kind::Rook => {
                self.generate_dama_step(r, c, p, moves);
                self.generate_rook(r, c, p, moves);
            }
            Kind::Queen => {
                self.generate_rook(r, c, p, moves);
                self.generate_bishop(r, c, p, moves);
            }
            Kind::King => self.generate_king(r, c, p, moves),
        }
    }

    fn promo_rank(color: Color) -> usize {
        match color {
            Color::White => 0,
            Color::Black => 7,
        }
    }

    fn push_move(
        &self,
        from: Square,
        to: Square,
        p: Piece,
        captured: Option<(Piece, Square)>,
        moves: &mut Vec<Move>,
    ) {
        let is_promotion = p.kind == Kind::Pawn && to.0 == Self::promo_rank(p.color);
        moves.push(Move {
            from,
            to,
            piece: p,
            captured,
            is_promotion,
        });
    }

    fn generate_pawn(&self, r: usize, c: usize, p: Piece, moves: &mut Vec<Move>) {
        let dir: isize = if p.color == Color::White { -1 } else { 1 };
        let start_rank = if p.color == Color::White { 6 } else { 1 };
        let from = (r, c);

        // one forward
        let nr = r as isize + dir;
        if (0..8).contains(&nr) {
            let nr = nr as usize;
            if self.board[nr][c].is_none() {
                self.push_move(from, (nr, c), p, None, moves);
                // two forward from starting rank
                let nr2 = r as isize + dir * 2;
                if r == start_rank && (0..8).contains(&nr2) && self.board[nr2 as usize][c].is_none()
                {
                    self.push_move(from, (nr2 as usize, c), p, None, moves);
                }
            }

            // diagonal captures
            for dc in [-1isize, 1] {
                let nc = c as isize + dc;
                if !(0..8).contains(&nc) {
                    continue;
                }
                let nc = nc as usize;
                if let Some(target) = self.board[nr][nc] {
                    if target.color != p.color {
                        self.push_move(from, (nr, nc), p, Some((target, (nr, nc))), moves);
                    }
                }
                if let Some(ep) = self.en_passant {
                    if ep == (nr, nc) {
                        if let Some(ep_pawn) = self.board[r][nc] {
                            self.push_move(from, (nr, nc), p, Some((ep_pawn, (r, nc))), moves);
                        }
                    }
                }
            }
        }
    }

    fn generate_knight(&self, r: usize, c: usize, p: Piece, moves: &mut Vec<Move>) {
        let offsets = [
            (-2, -1),
            (-2, 1),
            (-1, -2),
            (-1, 2),
            (1, -2),
            (1, 2),
            (2, -1),
            (2, 1),
        ];
        for (dr, dc) in offsets {
            let nr = r as isize + dr;
            let nc = c as isize + dc;
            if !(0..8).contains(&nr) || !(0..8).contains(&nc) {
                continue;
            }
            let (nr, nc) = (nr as usize, nc as usize);
            let captured = match self.board[nr][nc] {
                Some(t) if t.color == p.color => continue,
                Some(t) => Some((t, (nr, nc))),
                None => None,
            };
            self.push_move((r, c), (nr, nc), p, captured, moves);
        }
    }

    fn generate_bishop(&self, r: usize, c: usize, p: Piece, moves: &mut Vec<Move>) {
        for (dr, dc) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
            for i in 1..8 {
                let nr = r as isize + dr * i;
                let nc = c as isize + dc * i;
                if !(0..8).contains(&nr) || !(0..8).contains(&nc) {
                    break;
                }
                let (nr, nc) = (nr as usize, nc as usize);
                match self.board[nr][nc] {
                    None => self.push_move((r, c), (nr, nc), p, None, moves),
                    Some(t) if t.color != p.color => {
                        self.push_move((r, c), (nr, nc), p, Some((t, (nr, nc))), moves);
                        break;
                    }
                    _ => break,
                }
            }
        }
    }

    fn generate_rook(&self, r: usize, c: usize, p: Piece, moves: &mut Vec<Move>) {
        for (dr, dc) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            for i in 1..8 {
                let nr = r as isize + dr * i;
                let nc = c as isize + dc * i;
                if !(0..8).contains(&nr) || !(0..8).contains(&nc) {
                    break;
                }
                let (nr, nc) = (nr as usize, nc as usize);
                match self.board[nr][nc] {
                    None => self.push_move((r, c), (nr, nc), p, None, moves),
                    Some(t) if t.color != p.color => {
                        self.push_move((r, c), (nr, nc), p, Some((t, (nr, nc))), moves);
                        break;
                    }
                    _ => break,
                }
            }
        }
    }

    fn generate_king(&self, r: usize, c: usize, p: Piece, moves: &mut Vec<Move>) {
        for (dr, dc) in [
            (-1, -1),
            (-1, 0),
            (-1, 1),
            (0, -1),
            (0, 1),
            (1, -1),
            (1, 0),
            (1, 1),
        ] {
            let nr = r as isize + dr;
            let nc = c as isize + dc;
            if !(0..8).contains(&nr) || !(0..8).contains(&nc) {
                continue;
            }
            let (nr, nc) = (nr as usize, nc as usize);
            let captured = match self.board[nr][nc] {
                Some(t) if t.color == p.color => continue,
                Some(t) => Some((t, (nr, nc))),
                None => None,
            };
            self.push_move((r, c), (nr, nc), p, captured, moves);
        }
    }

    /// Checker-style one-step diagonal move forward.
    fn generate_dama_step(&self, r: usize, c: usize, p: Piece, moves: &mut Vec<Move>) {
        let dir: isize = if p.color == Color::White { -1 } else { 1 };
        for dc in [-1isize, 1] {
            let nr = r as isize + dir;
            let nc = c as isize + dc;
            if (0..8).contains(&nr) && (0..8).contains(&nc) {
                let (nr, nc) = (nr as usize, nc as usize);
                if self.board[nr][nc].is_none() {
                    self.push_move((r, c), (nr, nc), p, None, moves);
                }
            }
        }
    }

    /// Checker-style two-step diagonal jump over an enemy piece, landing empty.
    fn generate_dama_jump(&self, r: usize, c: usize, p: Piece, moves: &mut Vec<Move>) {
        let dir: isize = if p.color == Color::White { -1 } else { 1 };

        // two-step jump capture
        for dc in [-2isize, 2] {
            let nr = r as isize + dir * 2;
            let nc = c as isize + dc;
            if !(0..8).contains(&nr) || !(0..8).contains(&nc) {
                continue;
            }
            let (nr, nc) = (nr as usize, nc as usize);
            if self.board[nr][nc].is_some() {
                continue;
            }
            let mid_r = (r as isize + dir) as usize;
            let mid_c = (c as isize + dc / 2) as usize;
            if let Some(mid) = self.board[mid_r][mid_c] {
                if mid.color != p.color {
                    self.push_move((r, c), (nr, nc), p, Some((mid, (mid_r, mid_c))), moves);
                }
            }
        }
    }

    // ---------- check / pin detection ----------

    /// True if `side`'s tracked king is attacked. Pins need no extra
    /// machinery: `legal_moves` filters every candidate by simulation.
    fn king_is_attacked(&self, side: Color) -> bool {
        let Some((sr, sc)) = self.king_of(side) else {
            return false;
        };
        let enemy = side.opposite();

        let mut in_check = false;

        let directions: [(isize, isize); 8] = [
            (-1, 0),
            (1, 0),
            (0, -1),
            (0, 1),
            (-1, -1),
            (-1, 1),
            (1, -1),
            (1, 1),
        ];

        for (j, d) in directions.iter().enumerate() {
            for i in 1..=7isize {
                let er = sr as isize + d.0 * i;
                let ec = sc as isize + d.1 * i;
                if !(0..8).contains(&er) || !(0..8).contains(&ec) {
                    break;
                }
                let (er, ec) = (er as usize, ec as usize);

                match self.board[er][ec] {
                    None => {}
                    Some(p) => {
                        let attacks_along = (j <= 3 && p.kind == Kind::Rook)
                            || (j >= 4 && p.kind == Kind::Bishop)
                            || (i == 1 && p.kind == Kind::Pawn && pawn_attacks_along(enemy, j))
                            || p.kind == Kind::Queen
                            || (i == 1 && p.kind == Kind::King);
                        if p.color == enemy && attacks_along {
                            in_check = true;
                        }
                        break;
                    }
                }
            }
        }

        // knight checks
        for (dr, dc) in [
            (-2, -1),
            (-2, 1),
            (-1, -2),
            (-1, 2),
            (1, -2),
            (1, 2),
            (2, -1),
            (2, 1),
        ] {
            let er = sr as isize + dr;
            let ec = sc as isize + dc;
            if !(0..8).contains(&er) || !(0..8).contains(&ec) {
                continue;
            }
            let (er, ec) = (er as usize, ec as usize);
            if let Some(p) = self.board[er][ec] {
                if p.color == enemy && p.kind == Kind::Knight {
                    in_check = true;
                }
            }
        }

        // Dama jump checks: every piece can jump two diagonals forward over
        // an enemy piece. If the king is the jumped piece and the landing
        // square beyond it is empty, that jump can capture the king.
        let jump_dir: isize = if enemy == Color::White { -1 } else { 1 };
        for dc in [-1isize, 1] {
            let ar = sr as isize - jump_dir;
            let ac = sc as isize - dc;
            let lr = sr as isize + jump_dir;
            let lc = sc as isize + dc;
            if !(0..8).contains(&ar)
                || !(0..8).contains(&ac)
                || !(0..8).contains(&lr)
                || !(0..8).contains(&lc)
            {
                continue;
            }
            if self.board[lr as usize][lc as usize].is_some() {
                continue;
            }
            if let Some(p) = self.board[ar as usize][ac as usize] {
                if p.color == enemy {
                    in_check = true;
                    break;
                }
            }
        }

        in_check
    }

    // ---------- apply / undo ----------

    pub fn apply(&mut self, mv: Move) -> Outcome {
        debug_assert!(
            self.pending.is_none(),
            "apply called while a decision is pending"
        );
        debug_assert_eq!(
            self.board[mv.from.0][mv.from.1],
            Some(mv.piece),
            "apply: the board does not hold that piece on `from`"
        );
        debug_assert_eq!(
            mv.piece.color,
            self.side_to_move(),
            "apply called for the wrong side"
        );
        debug_assert!(
            self.legal_moves().contains(&mv),
            "apply called with an illegal move"
        );
        let prev_en_passant = self.en_passant;
        self.apply_core(mv);
        self.history.push(LogEntry::Move {
            mv,
            promoted_to: None,
            prev_en_passant,
        });

        if !mv.is_promotion {
            return self.check_terminal();
        }

        let color = mv.piece.color;
        match self.promotion_count(color) {
            0 => {
                // 1st: auto-queen, then spawn the OPPONENT's king if they
                // don't already have one (e.g. they promoted to King first).
                self.complete_promotion(mv.to, Kind::Queen);
                let enemy = color.opposite();
                if self.king_of(enemy).is_some() {
                    return self.check_terminal();
                }
                // A new king may not appear in check.
                let candidates = self.king_placement_candidates(enemy);
                if candidates.is_empty() {
                    // Every empty square is attacked: stay kingless rather
                    // than create a king in check.
                    return self.check_terminal();
                }
                self.pending = Some(Pending::KingPlacement {
                    placing_color: enemy,
                });
                Outcome::NeedsKingPlacement {
                    placing_color: enemy,
                    candidates,
                }
            }
            1 => {
                // 2nd: player picks Q/R/N; King only if they have none.
                self.pending = Some(Pending::Promotion { square: mv.to });
                Outcome::NeedsPromotionChoice {
                    square: mv.to,
                    color,
                }
            }
            n if n % 2 == 0 => {
                // 3rd, 5th, ...: auto-bishop.
                self.complete_promotion(mv.to, Kind::Bishop);
                self.check_terminal()
            }
            _ => {
                // 4th, 6th, ...: same choice; King only if they have none.
                self.pending = Some(Pending::Promotion { square: mv.to });
                Outcome::NeedsPromotionChoice {
                    square: mv.to,
                    color,
                }
            }
        }
    }

    pub fn choose_promotion(&mut self, kind: Kind) -> Outcome {
        match self.pending.take() {
            Some(Pending::Promotion { square }) => {
                let color = self.board[square.0][square.1]
                    .expect("promotion square must be occupied")
                    .color;
                assert!(
                    kind != Kind::King || self.king_of(color).is_none(),
                    "cannot promote to a second king"
                );
                assert!(
                    self.promotion_choices(square).contains(&kind),
                    "invalid promotion choice: {kind:?}"
                );
                self.complete_promotion(square, kind);
                self.check_terminal()
            }
            other => {
                self.pending = other;
                panic!("choose_promotion called without pending promotion");
            }
        }
    }

    pub fn place_king(&mut self, square: Square) -> Outcome {
        match self.pending.take() {
            Some(Pending::KingPlacement { placing_color }) => {
                debug_assert!(
                    self.king_of(placing_color).is_none(),
                    "placing a second king"
                );
                let occupant = self.board[square.0][square.1];
                let from_pawn =
                    occupant.is_some_and(|p| p.color == placing_color && p.kind == Kind::Pawn);
                assert!(
                    occupant.is_none() || from_pawn,
                    "place_king called with invalid square"
                );
                assert!(
                    !self.would_be_in_check(placing_color, square),
                    "place_king would create a king in check"
                );
                assert!(
                    self.king_placement_candidates(placing_color)
                        .contains(&square),
                    "place_king called with an unoffered square"
                );
                self.board[square.0][square.1] = Some(Piece::new(placing_color, Kind::King));
                match placing_color {
                    Color::White => self.white_king = Some(square),
                    Color::Black => self.black_king = Some(square),
                }
                self.history.push(LogEntry::KingPlacement {
                    color: placing_color,
                    square,
                    from_pawn,
                });
                self.check_terminal()
            }
            other => {
                self.pending = other;
                panic!("place_king called without pending king placement");
            }
        }
    }

    /// Undo one move, including any pending decision it opened. A king
    /// placement is undone together with the promotion that created it.
    pub fn undo(&mut self) -> bool {
        self.pending = None;
        let Some(entry) = self.history.pop() else {
            return false;
        };
        match entry {
            LogEntry::Move {
                mv,
                promoted_to,
                prev_en_passant,
            } => {
                self.rewind_move(mv, promoted_to, prev_en_passant);
                true
            }
            LogEntry::KingPlacement {
                color,
                square,
                from_pawn,
            } => {
                self.board[square.0][square.1] = if from_pawn {
                    Some(Piece::new(color, Kind::Pawn))
                } else {
                    None
                };
                match color {
                    Color::White => self.white_king = None,
                    Color::Black => self.black_king = None,
                }
                // The placement was pushed right after its promotion, so undo
                // both; otherwise the opponent stays stranded kingless.
                debug_assert!(
                    matches!(self.history.last(), Some(LogEntry::Move { .. })),
                    "king placement without a promotion beneath it"
                );
                if let Some(LogEntry::Move {
                    mv,
                    promoted_to,
                    prev_en_passant,
                }) = self.history.pop()
                {
                    self.rewind_move(mv, promoted_to, prev_en_passant);
                }
                true
            }
        }
    }

    /// Undo up to `moves` full moves. A promotion and its king placement
    /// count as one. Returns the number of moves actually undone.
    pub fn undo_moves(&mut self, moves: usize) -> usize {
        let mut undone = 0;
        while undone < moves && self.undo() {
            undone += 1;
        }
        undone
    }

    // ---------- internals ----------

    fn apply_core(&mut self, mv: Move) {
        self.board[mv.from.0][mv.from.1] = None;
        if let Some((_, cap_sq)) = mv.captured {
            self.board[cap_sq.0][cap_sq.1] = None;
        }
        self.board[mv.to.0][mv.to.1] = Some(mv.piece);

        if mv.piece.kind == Kind::King {
            match mv.piece.color {
                Color::White => self.white_king = Some(mv.to),
                Color::Black => self.black_king = Some(mv.to),
            }
        }

        let dr = mv.from.0 as isize - mv.to.0 as isize;
        self.en_passant = if mv.piece.kind == Kind::Pawn && dr.abs() == 2 && mv.from.1 == mv.to.1 {
            Some(((mv.from.0 + mv.to.0) / 2, mv.from.1))
        } else {
            None
        };

        self.white_to_move = !self.white_to_move;
    }

    /// Bare position for simulation: no history, pending decision or
    /// promotion log, so a legal-move scan does not copy them per candidate.
    fn scratch(&self) -> GameState {
        GameState {
            board: self.board,
            white_to_move: self.white_to_move,
            white_king: self.white_king,
            black_king: self.black_king,
            en_passant: self.en_passant,
            history: Vec::new(),
            pending: None,
            white_promotions: Vec::new(),
            black_promotions: Vec::new(),
        }
    }

    fn simulate(&self, mv: Move) -> GameState {
        let mut s = self.scratch();
        s.apply_core(mv);
        s
    }

    fn rewind_move(
        &mut self,
        mv: Move,
        promoted_to: Option<Kind>,
        prev_en_passant: Option<Square>,
    ) {
        self.board[mv.to.0][mv.to.1] = None;
        if let Some((cap, cap_sq)) = mv.captured {
            self.board[cap_sq.0][cap_sq.1] = Some(cap);
        }
        self.board[mv.from.0][mv.from.1] = Some(mv.piece);
        if mv.piece.kind == Kind::King {
            match mv.piece.color {
                Color::White => self.white_king = Some(mv.from),
                Color::Black => self.black_king = Some(mv.from),
            }
        }
        if let Some(kind) = promoted_to {
            let log = match mv.piece.color {
                Color::White => &mut self.white_promotions,
                Color::Black => &mut self.black_promotions,
            };
            log.pop();
            if kind == Kind::King {
                match mv.piece.color {
                    Color::White => self.white_king = None,
                    Color::Black => self.black_king = None,
                }
            }
        }
        self.white_to_move = !self.white_to_move;
        self.en_passant = prev_en_passant;
    }

    /// Would `color`'s king be in check if one stood on `square`?
    fn would_be_in_check(&self, color: Color, square: Square) -> bool {
        let mut probe = self.scratch();
        probe.board[square.0][square.1] = Some(Piece::new(color, Kind::King));
        match color {
            Color::White => probe.white_king = Some(square),
            Color::Black => probe.black_king = Some(square),
        }
        probe.is_in_check(color)
    }

    /// Safe squares the opponent's new king may appear on: their pawns while
    /// any is safe, otherwise any empty square so no side stays kingless.
    fn king_placement_candidates(&self, color: Color) -> Vec<Square> {
        let pawns: Vec<Square> = self
            .squares_with(color, Kind::Pawn)
            .into_iter()
            .filter(|&sq| !self.would_be_in_check(color, sq))
            .collect();
        if !pawns.is_empty() {
            return pawns;
        }
        (0..8)
            .flat_map(|r| (0..8).map(move |c| (r, c)))
            .filter(|&(r, c)| self.board[r][c].is_none() && !self.would_be_in_check(color, (r, c)))
            .collect()
    }

    fn complete_promotion(&mut self, square: Square, kind: Kind) {
        let color = self.board[square.0][square.1]
            .expect("promotion square must be occupied")
            .color;
        self.board[square.0][square.1] = Some(Piece::new(color, kind));
        if kind == Kind::King {
            debug_assert!(self.king_of(color).is_none(), "promotion to a second king");
            match color {
                Color::White => self.white_king = Some(square),
                Color::Black => self.black_king = Some(square),
            }
        }
        let log = match color {
            Color::White => &mut self.white_promotions,
            Color::Black => &mut self.black_promotions,
        };
        log.push((square, kind));
        if let Some(LogEntry::Move { promoted_to, .. }) = self.history.last_mut() {
            *promoted_to = Some(kind);
        }
    }

    fn squares_with(&self, color: Color, kind: Kind) -> Vec<Square> {
        let mut out = Vec::new();
        for (r, row) in self.board.iter().enumerate() {
            for (c, square) in row.iter().enumerate() {
                if let Some(p) = square {
                    if p.color == color && p.kind == kind {
                        out.push((r, c));
                    }
                }
            }
        }
        out
    }

    /// Half-moves since the last pawn move or capture; king placement is a
    /// side effect of a promotion and does not count as a move.
    fn halfmoves_since_progress(&self) -> usize {
        let mut halfmoves = 0;
        for entry in self.history.iter().rev() {
            match entry {
                LogEntry::Move { mv, .. } => {
                    if mv.piece.kind == Kind::Pawn || mv.captured.is_some() {
                        break;
                    }
                    halfmoves += 1;
                }
                LogEntry::KingPlacement { .. } => {}
            }
        }
        halfmoves
    }

    /// Same position for repetition purposes: castling rights do not exist
    /// here, but king tracking and promotion counts do change what follows.
    fn same_position(&self, other: &Self) -> bool {
        self.board == other.board
            && self.white_to_move == other.white_to_move
            && self.en_passant == other.en_passant
            && self.white_king == other.white_king
            && self.black_king == other.black_king
            && self.white_promotions.len() == other.white_promotions.len()
            && self.black_promotions.len() == other.black_promotions.len()
    }

    /// The current position occurred three times. Replaying history with
    /// undo keeps this stateless; a long game pays a linear scan per move.
    fn is_threefold_repetition(&self) -> bool {
        let mut probe = self.clone();
        let mut seen = 1;
        while probe.undo() {
            if probe.same_position(self) {
                seen += 1;
                if seen >= 3 {
                    return true;
                }
            }
        }
        false
    }

    /// No pawn, rook or queen, and at most one minor per side. The variant
    /// starts kingless, so a missing king gets no verdict.
    fn is_insufficient_material(&self) -> bool {
        if self.white_king.is_none() || self.black_king.is_none() {
            return false;
        }
        let mut knights = 0;
        let mut bishops: Vec<(Color, Square)> = Vec::new();
        for (r, row) in self.board.iter().enumerate() {
            for (c, square) in row.iter().enumerate() {
                let Some(piece) = square else { continue };
                match piece.kind {
                    Kind::Pawn | Kind::Rook | Kind::Queen => return false,
                    Kind::Knight => knights += 1,
                    Kind::Bishop => bishops.push((piece.color, (r, c))),
                    Kind::King => {}
                }
            }
        }
        match (knights, bishops.as_slice()) {
            (0, []) => true,            // K vs K
            (0, [_]) | (1, []) => true, // K+B or K+N vs K
            (0, [(a, a_sq), (b, b_sq)]) => {
                // K+B vs K+B is dead only on same-coloured squares.
                a != b && (a_sq.0 + a_sq.1) % 2 == (b_sq.0 + b_sq.1) % 2
            }
            _ => false,
        }
    }

    fn check_terminal(&self) -> Outcome {
        // The caller needs these moves anyway; hand them back instead of
        // making the UI generate the same list again.
        let legal = self.legal_moves();
        if legal.is_empty() {
            return if self.is_in_check(self.side_to_move()) {
                Outcome::Checkmate {
                    winner: self.side_to_move().opposite(),
                }
            } else {
                Outcome::Stalemate
            };
        }
        let reason = if self.is_insufficient_material() {
            DrawReason::InsufficientMaterial
        } else if self.halfmoves_since_progress() >= 100 {
            DrawReason::FiftyMove
        } else if self.is_threefold_repetition() {
            DrawReason::ThreefoldRepetition
        } else {
            return Outcome::Continue { legal };
        };
        Outcome::Draw { reason }
    }
}

impl Default for GameState {
    fn default() -> Self {
        Self::new()
    }
}

fn pawn_attacks_along(enemy: Color, direction_index: usize) -> bool {
    match enemy {
        Color::White => direction_index == 6 || direction_index == 7,
        Color::Black => direction_index == 4 || direction_index == 5,
    }
}

#[cfg(test)]
mod tests;
