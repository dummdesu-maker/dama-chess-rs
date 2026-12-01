//! Dama-Chess — egui front-end.
//!
//! The rules live entirely in `dama-core`; this crate only:
//!   1. draws the 8x8 board,
//!   2. translates clicks into `GameState::apply`,
//!   3. shows the promotion modal and handles king placement on the board.

#![forbid(unsafe_code)]

use dama_core::{Color, DrawReason, GameState, Kind, Move, Outcome, Square};
use eframe::egui;

// ---------- UI phase ----------

enum Phase {
    Playing {
        selected: Option<Square>,
        legal: Vec<Move>,
    },
    Promotion {
        square: Square,
        color: Color,
    },
    KingPlacement {
        placing_color: Color,
        candidates: Vec<Square>,
    },
    GameOver {
        title: &'static str,
        message: String,
    },
}

// ---------- App ----------

struct DamaApp {
    state: GameState,
    phase: Phase,
    /// The most recent move, highlighted on the board.
    last_move: Option<(Square, Square)>,
}

/// What the board should highlight for the current selection:
/// `(destinations, enemy squares that would be captured)`.
///
/// The capture squares are read from `Move::captured` rather than inferred
/// from "the destination is occupied". That inference only holds for chess
/// captures, where the victim stands on the destination; a dama jump lands on
/// the empty square *beyond* its victim, and en passant lands diagonally in
/// front of it.
fn selection_highlights(legal: &[Move], selected: Option<Square>) -> (Vec<Square>, Vec<Square>) {
    let mut targets = Vec::new();
    let mut captures = Vec::new();
    let Some(from) = selected else {
        return (targets, captures);
    };
    for mv in legal.iter().filter(|m| m.from == from) {
        targets.push(mv.to);
        if let Some((_, victim)) = mv.captured {
            captures.push(victim);
        }
    }
    (targets, captures)
}

impl DamaApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        Self::with_state(GameState::new())
    }

    /// Split out from [`Self::new`] so tests can build an app from an arbitrary
    /// position without an `eframe::CreationContext`.
    fn with_state(state: GameState) -> Self {
        let legal = state.legal_moves();
        Self {
            state,
            phase: Phase::Playing {
                selected: None,
                legal,
            },
            last_move: None,
        }
    }

    fn handle_outcome(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Continue { legal } => {
                self.phase = Phase::Playing {
                    selected: None,
                    legal,
                };
            }
            Outcome::NeedsPromotionChoice { square, color } => {
                self.phase = Phase::Promotion { square, color };
            }
            Outcome::NeedsKingPlacement {
                placing_color,
                candidates,
            } => {
                self.phase = Phase::KingPlacement {
                    placing_color,
                    candidates,
                };
            }
            Outcome::Checkmate { winner } => {
                let name = match winner {
                    Color::White => "White",
                    Color::Black => "Black",
                };
                self.phase = Phase::GameOver {
                    title: "Checkmate",
                    message: format!("{name} wins"),
                };
            }
            Outcome::Stalemate => {
                self.phase = Phase::GameOver {
                    title: "Stalemate",
                    message: "Draw — no legal moves".into(),
                };
            }
            Outcome::Draw { reason } => {
                let message = match reason {
                    DrawReason::FiftyMove => "Draw — 50-move rule",
                    DrawReason::ThreefoldRepetition => "Draw — threefold repetition",
                    DrawReason::InsufficientMaterial => "Draw — insufficient material",
                };
                self.phase = Phase::GameOver {
                    title: "Draw",
                    message: message.into(),
                };
            }
        }
    }

    fn enter_playing(&mut self) {
        let legal = self.state.legal_moves();
        self.phase = Phase::Playing {
            selected: None,
            legal,
        };
    }

    fn reset(&mut self) {
        self.state = GameState::new();
        self.last_move = None;
        self.enter_playing();
    }

    fn undo(&mut self) {
        // Also works while a promotion or king placement is pending: the core
        // rewinds the move that opened the decision.
        if self.state.undo() {
            self.last_move = None;
            self.enter_playing();
        }
    }

    fn undo_moves(&mut self, moves: usize) {
        // Reached from the game-over dialog. The core skips king-placement
        // side effects, so this really rewinds `moves` moves.
        if self.state.undo_moves(moves) > 0 {
            self.last_move = None;
            self.enter_playing();
        }
    }

    fn handle_click(&mut self, sq: Square) {
        // King placement is a board interaction: only the highlighted pawns
        // are selectable, and clicking one resolves the decision immediately.
        if let Phase::KingPlacement { candidates, .. } = &self.phase {
            if candidates.contains(&sq) {
                let outcome = self.state.place_king(sq);
                self.handle_outcome(outcome);
            }
            return;
        }

        let Phase::Playing { selected, legal } = &self.phase else {
            return;
        };

        // Resolve the click into a move *before* mutating `self`, so the borrow
        // of `self.phase` is done by the time we apply anything.
        let chosen = (*selected).and_then(|sel| {
            // 1. The clicked square is a destination.
            if let Some(mv) = legal.iter().find(|m| m.from == sel && m.to == sq) {
                return Some(*mv);
            }
            // 2. The clicked square holds a piece this move captures, but is not
            //    the destination: a dama jump lands *beyond* its victim and an
            //    en-passant capture lands *in front of* one. The victim is the
            //    piece the player aims at, so accept it when exactly one move
            //    claims it — the landing square works either way.
            let mut claims = legal
                .iter()
                .filter(|m| m.from == sel && m.captured.is_some_and(|(_, victim)| victim == sq));
            match (claims.next(), claims.next()) {
                (Some(mv), None) => Some(*mv),
                _ => None,
            }
        });

        if let Some(mv) = chosen {
            self.play(mv);
            return;
        }

        let own = self.state.board()[sq.0][sq.1]
            .map(|p| p.color == self.state.side_to_move())
            .unwrap_or(false);

        let Phase::Playing { selected, .. } = &mut self.phase else {
            return;
        };
        *selected = if own && *selected != Some(sq) {
            Some(sq)
        } else {
            None
        };
    }

    /// Apply `mv` and move the UI to whatever phase the outcome requires.
    fn play(&mut self, mv: Move) {
        let from = mv.from;
        let outcome = self.state.apply(mv);
        self.last_move = Some((from, mv.to));
        self.handle_outcome(outcome);
    }

    fn draw_status(&mut self, ui: &mut egui::Ui) {
        let mut take_back = false;
        ui.horizontal(|ui| {
            if let Phase::GameOver { message, .. } = &self.phase {
                ui.label(egui::RichText::new("Game over").strong());
                ui.separator();
                ui.label(message.clone());
                ui.separator();
                if let Some((from, to)) = self.last_move {
                    ui.label(format!("last: {}–{}", square_name(from), square_name(to)));
                    ui.separator();
                }
                ui.label(
                    egui::RichText::new("Z undo  ·  R reset  ·  Esc quit")
                        .small()
                        .color(egui::Color32::from_gray(120)),
                );
                return;
            }

            if let Phase::KingPlacement {
                placing_color,
                candidates,
            } = &self.phase
            {
                let side = match placing_color {
                    Color::White => "White",
                    Color::Black => "Black",
                };
                let converts_pawn = candidates
                    .iter()
                    .any(|&(r, c)| self.state.board()[r][c].is_some());
                let (title, hint) = if converts_pawn {
                    (
                        format!("Choose a highlighted {side} pawn — it becomes {side}'s King"),
                        "Click the pawn on the board",
                    )
                } else {
                    (
                        format!("Choose a highlighted square for {side}'s King"),
                        "No safe pawn is left, so the King takes an empty square",
                    )
                };
                ui.label(egui::RichText::new(title).strong());
                ui.separator();
                ui.label(
                    egui::RichText::new(hint)
                        .small()
                        .color(egui::Color32::from_gray(120)),
                );
                ui.separator();
                if ui.button("Take back move").clicked() {
                    take_back = true;
                }
                ui.label(
                    egui::RichText::new("Z also takes it back")
                        .small()
                        .color(egui::Color32::from_gray(120)),
                );
                return;
            }

            let (side, turn_color) = if self.state.side_to_move() == Color::White {
                ("White", egui::Color32::from_gray(240))
            } else {
                ("Black", egui::Color32::from_gray(80))
            };
            ui.label(egui::RichText::new("●").color(turn_color));
            ui.label(egui::RichText::new(format!("{side} to move")).strong());
            ui.separator();
            if let Some((from, to)) = self.last_move {
                ui.label(format!("last: {}–{}", square_name(from), square_name(to)));
            }
            ui.separator();
            ui.label(
                egui::RichText::new("Z undo  ·  R reset  ·  Esc quit")
                    .small()
                    .color(egui::Color32::from_gray(120)),
            );
        });
        if take_back {
            self.undo();
        }
    }

    fn draw_board(&mut self, ui: &mut egui::Ui) {
        let available = ui.available_size();
        let side = available.x.min(available.y);
        let sq = side / 8.0;
        let origin = ui.cursor().min;
        ui.allocate_space(egui::vec2(side, side));

        // Snapshot what we need from the phase *before* the loop, so no borrow
        // of `self.phase` is live when we call `self.handle_click`. Also:
        // filter destinations by the selected square — the Python original did
        // this; my first pass forgot it and highlighted every legal move.
        //
        // Captures are collected from `Move::captured` rather than inferred
        // from "destination square is occupied": that inference only works for
        // chess captures, where the victim *is* the destination. Dama jumps and
        // en passant land on an empty square and leave the victim elsewhere.
        let (selected, legal_targets, capture_targets, king_candidates): (
            Option<Square>,
            Vec<Square>,
            Vec<Square>,
            Vec<Square>,
        ) = match &self.phase {
            Phase::Playing { selected, legal } => {
                let (targets, captures) = selection_highlights(legal, *selected);
                (*selected, targets, captures, Vec::new())
            }
            Phase::KingPlacement { candidates, .. } => {
                (None, Vec::new(), Vec::new(), candidates.clone())
            }
            _ => (None, Vec::new(), Vec::new(), Vec::new()),
        };

        let playing = matches!(self.phase, Phase::Playing { .. });
        let white_in_check = self.state.is_in_check(Color::White);
        let black_in_check = self.state.is_in_check(Color::Black);

        let dark = egui::Color32::from_rgb(181, 136, 99);
        let light = egui::Color32::from_rgb(240, 217, 181);
        let sel_color = egui::Color32::from_rgba_premultiplied(80, 120, 255, 120);
        let dot_color = egui::Color32::from_rgba_premultiplied(40, 160, 80, 160);
        let last_color = egui::Color32::from_rgba_premultiplied(255, 230, 100, 90);
        let king_sel_color = egui::Color32::from_rgba_premultiplied(255, 200, 40, 120);
        let king_ring_color = egui::Color32::from_rgb(255, 190, 0);
        let check_color = egui::Color32::from_rgba_premultiplied(220, 40, 40, 120);
        let check_ring_color = egui::Color32::from_rgb(230, 30, 30);

        let mut clicked: Option<Square> = None;

        for r in 0..8 {
            for c in 0..8 {
                let rect = egui::Rect::from_min_size(
                    origin + egui::vec2(c as f32 * sq, r as f32 * sq),
                    egui::vec2(sq, sq),
                );
                let is_king_candidate = king_candidates.contains(&(r, c));

                let bg = if (r + c) % 2 == 0 { light } else { dark };
                ui.painter().rect_filled(rect, 0.0, bg);

                if let Some((from, to)) = self.last_move {
                    if (r, c) == from || (r, c) == to {
                        ui.painter().rect_filled(rect, 0.0, last_color);
                    }
                }

                if Some((r, c)) == selected {
                    ui.painter().rect_filled(rect, 0.0, sel_color);
                }

                // A green ring marks a piece that dies: the destination of a
                // chess capture, the victim a dama jump hops over, or a pawn
                // taken en passant. Quiet destinations get a small green dot.
                // Ringing `capture_targets` is what makes the dama take show
                // up on the jumped piece, which sits between `from` and `to`.
                let is_capture_square = capture_targets.contains(&(r, c));
                if is_capture_square
                    || (legal_targets.contains(&(r, c)) && self.state.board()[r][c].is_some())
                {
                    ui.painter().circle_stroke(
                        rect.center(),
                        sq * 0.42,
                        egui::Stroke::new(sq * 0.06, dot_color),
                    );
                } else if legal_targets.contains(&(r, c)) {
                    ui.painter()
                        .circle_filled(rect.center(), sq * 0.14, dot_color);
                }

                if is_king_candidate {
                    ui.painter().rect_filled(rect, 0.0, king_sel_color);
                    ui.painter().circle_stroke(
                        rect.center(),
                        sq * 0.44,
                        egui::Stroke::new(sq * 0.07, king_ring_color),
                    );
                }

                if let Some(p) = self.state.board()[r][c] {
                    let king_in_check = p.kind == Kind::King
                        && match p.color {
                            Color::White => white_in_check,
                            Color::Black => black_in_check,
                        };
                    if king_in_check {
                        ui.painter().rect_filled(rect, 0.0, check_color);
                        ui.painter().circle_stroke(
                            rect.center(),
                            sq * 0.44,
                            egui::Stroke::new(sq * 0.07, check_ring_color),
                        );
                    }

                    let glyph = p.kind.unicode();
                    let font = egui::FontId::proportional(sq * 0.78);
                    ui.painter().text(
                        rect.center() + egui::vec2(1.5, 1.5),
                        egui::Align2::CENTER_CENTER,
                        glyph,
                        font.clone(),
                        egui::Color32::from_black_alpha(160),
                    );
                    let fill = match p.color {
                        Color::White => egui::Color32::from_rgb(250, 250, 250),
                        Color::Black => egui::Color32::from_rgb(25, 25, 25),
                    };
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        glyph,
                        font,
                        fill,
                    );
                }

                let resp = ui.interact(rect, egui::Id::new(("sq", r, c)), egui::Sense::click());
                // Every square a click acts on gets the hand cursor, including
                // the ringed victim of a dama jump or en passant (its landing
                // square is empty, so the piece itself is the obvious target).
                // Own pieces are selectable, so they get the hand too.
                let own_piece =
                    self.state.board()[r][c].is_some_and(|p| p.color == self.state.side_to_move());
                let actionable = is_king_candidate
                    || is_capture_square
                    || legal_targets.contains(&(r, c))
                    || (playing && own_piece);
                let resp = if actionable {
                    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                } else {
                    resp
                };
                if resp.clicked() {
                    clicked = Some((r, c));
                }
            }
        }

        // Deferred click handling — the phase borrow above has ended by now.
        if let Some(sq) = clicked {
            self.handle_click(sq);
        }
    }

    fn draw_modals(&mut self, ctx: &egui::Context) {
        let mut action: Option<Outcome> = None;
        let mut restart = false;
        let mut undo_two = false;
        let mut cancel = false;

        match &self.phase {
            Phase::Promotion { square, color } => {
                let mut picked: Option<Kind> = None;
                let choices = self.state.promotion_choices(*square);
                egui::Window::new("Promotion")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .show(ctx, |ui| {
                        ui.label(format!(
                            "Promote the {} pawn on {}:",
                            if *color == Color::White {
                                "white"
                            } else {
                                "black"
                            },
                            square_name(*square)
                        ));
                        ui.horizontal(|ui| {
                            for kind in choices {
                                let label = match kind {
                                    Kind::Queen => "Queen",
                                    Kind::Rook => "Rook",
                                    Kind::Bishop => "Bishop",
                                    Kind::Knight => "Knight",
                                    Kind::King => "King",
                                    Kind::Pawn => "Pawn",
                                };
                                if ui.button(format!("{} {label}", kind.unicode())).clicked() {
                                    picked = Some(kind);
                                }
                            }
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui.button("Take back move").clicked() {
                                cancel = true;
                            }
                            ui.label(
                                egui::RichText::new("Z also takes it back")
                                    .small()
                                    .color(egui::Color32::from_gray(140)),
                            );
                        });
                    });
                if let Some(kind) = picked {
                    action = Some(self.state.choose_promotion(kind));
                }
            }
            Phase::GameOver { title, message } => {
                let can_undo_two = self.state.move_count() >= 2;
                egui::Window::new(*title)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                    .show(ctx, |ui| {
                        ui.heading(message);
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button("Restart game").clicked() {
                                restart = true;
                            }
                            if ui
                                .add_enabled(can_undo_two, egui::Button::new("Undo 2 moves"))
                                .clicked()
                            {
                                undo_two = true;
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new("R restart  ·  Z undo last move")
                                .small()
                                .color(egui::Color32::from_gray(140)),
                        );
                    });
            }
            Phase::Playing { .. } | Phase::KingPlacement { .. } => {}
        }

        if cancel {
            self.undo();
            return;
        }
        if restart {
            self.reset();
            return;
        }
        if undo_two {
            self.undo_moves(2);
            return;
        }

        if let Some(outcome) = action {
            self.handle_outcome(outcome);
        }
    }
}

impl eframe::App for DamaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut reset = false;
        let mut undo = false;
        let mut quit = false;
        ctx.input(|i| {
            undo = pressed_once(i, egui::Key::Z);
            reset = pressed_once(i, egui::Key::R);
            quit = pressed_once(i, egui::Key::Escape);
        });
        if quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if reset {
            self.reset();
        }
        if undo {
            self.undo();
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical(|ui| {
                ui.add_space(4.0);
                self.draw_status(ui);
                ui.separator();
                let avail = ui.available_size();
                let side = avail.x.min(avail.y);
                ui.allocate_ui_with_layout(
                    egui::vec2(side, side),
                    egui::Layout::top_down(egui::Align::Min),
                    |child| self.draw_board(child),
                );
            });
        });

        self.draw_modals(ctx);
    }
}

/// Algebraic square name, e.g. `(6, 1)` -> `"b2"`.
fn square_name(square: Square) -> String {
    let file = (b'a' + square.1 as u8) as char;
    let rank = 8 - square.0;
    format!("{file}{rank}")
}

/// A fresh key press this frame; key-repeats are ignored, so holding a key
/// fires once.
fn pressed_once(input: &egui::InputState, key: egui::Key) -> bool {
    input.events.iter().any(|e| {
        matches!(
            e,
            egui::Event::Key { key: k, pressed: true, repeat: false, .. } if *k == key
        )
    })
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([640.0, 720.0])
            .with_min_inner_size([480.0, 560.0])
            .with_title("Dama-Chess"),
        ..Default::default()
    };
    eframe::run_native(
        "Dama-Chess",
        options,
        Box::new(|cc| Ok(Box::new(DamaApp::new(cc)))),
    )
}

#[cfg(test)]
mod tests;
