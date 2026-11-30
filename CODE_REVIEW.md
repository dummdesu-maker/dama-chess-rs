# Dama-Chess Rust — Code Review Findings

**Scope:** `C:\Users\USER\Documents\Cline\dama-chess-rs` (workspace: `dama-core`, `dama-ui`)  
**Commit reviewed:** `f1ac205` (“Highlight every capture, including dama jumps and en passant”)  
**Review date:** 2026-11-12  
**Last updated:** 2026-11-30 — #1–#10 fixed, UX polish fixed, Apache-2.0 `LICENSE` and CI added; *Second review* added below.  
**Status:** every first-review item is closed and the second review found no new rule bug in `dama-core`. Draw rules and reset/quit confirmation remain intentionally out of scope (a new feature, and the review itself calls confirmation "not necessarily a bug"). Line-number links point at `f1ac205`; use symbol names for current code.

---

## Executive summary

- The workspace built cleanly with all **25 tests passing** at review time; the working tree now has **40 tests passing under nextest**, with clippy clean and `cargo fmt --check` clean.
- The P0 king-capture bug, the illegal-promotion-kind hole, key-repeat shortcuts, unvalidated `apply`, `move_count` mis-counting king placements, and the kingless-opponent undo bug are fixed (§1–§6).
- Randomized state testing (about **25,000 plies** of apply/undo round-trips) found **no undo-restoration errors**.
- An independent check-detection reference matched `GameState::is_in_check` over about **16,000 positions**.
- A reachable rules/state-corruption bug existed: **kings could be captured**, and the captured king’s tracking field was never cleared. Fixed 2026-11-30.
- The P3 performance items (#7–#10), the UX polish, `LICENSE` and CI are fixed too (§7–§10 and *Minor UX / polish*). Draw rules and reset/quit confirmation were deliberately left out.

---

## Severity / effort legend

| Label | Meaning |
|---|---|
| **Impact: High** | Breaks game rules, corrupts state, or loses user data. |
| **Impact: Medium** | Wrong behaviour in reachable situations, or public-API rules violations. |
| **Impact: Low** | Cosmetic, edge-case, maintainability, or minor UX. |
| **Effort: Low** | Local change, likely under ~30 minutes. |
| **Effort: Medium** | Touches multiple files or requires API/test changes (~1–3 hours). |

**Recommended fix order:** P0 first, then P1, then P2/P3.

---

## Ranked backlog

| Rank | Finding | Impact | Effort | Priority |
|---|---|---|---|---|
| 1 | Kings can be captured; king tracking goes stale | High | Medium | **P0** — fixed |
| 2 | Holding `Z` repeatedly undoes moves (key-repeat) | Medium | Low | **P1** — fixed |
| 3 | `dama-core` accepts illegal promotion choices | Medium | Low | **P1** — fixed |
| 4 | `apply` does not validate move legality or pending state | Medium | Medium | **P2** — fixed |
| 5 | `move_count` counts king-placement entries, so “Undo 2 moves” is wrong | Low–Medium | Low | **P2** — fixed |
| 6 | Undoing a king placement strands the opponent kingless | Low–Medium | Medium | **P2** — fixed |
| 7 | Redundant dama one-step moves for bishops/queens/kings | Low | Low | **P3** — fixed |
| 8 | `simulate` clones the full history for every candidate move | Low–Medium | Medium | **P3** — fixed |
| 9 | Terminal check and UI each generate legal moves | Low–Medium | Medium | **P3** — fixed |
| 10 | Dead `pins`/`checks` computation and unused types | Low | Low | **P3** — fixed |

---

# Bugs and errors

## 1. Kings can be captured; king tracking goes stale — P0

**Status: fixed (2026-11-30).** See *Fix applied* at the end of this section.

### What happens

A king is treated as an ordinary capturable piece by the move generators. When one is captured, the engine removes the piece from the board but never clears the victim’s `white_king`/`black_king` field. The game then continues with a stale king location, so check detection, legal-move filtering, and mate/stalemate detection operate on a square that no longer contains a king.

### Reachable path A — promote to King on an attacked square

`choose_promotion(Kind::King)` creates the King without checking whether that square is attacked. Because the promotion move was legality-filtered while the side still had no king, the move is accepted; the new King can then be captured on the opponent’s next turn.

**Verified reproduction (coordinates are `(row, col)`, rows 0..7 top-to-bottom):**

1. White has no king and `promotion_count(White) == 1`.
2. Board contains:
   - White pawn at `(1,2)`
   - Black rook at `(0,5)`
   - `(0,3)` and `(0,4)` empty
   - A safe black king elsewhere
3. Apply White’s second promotion: `(1,2) -> (0,2)`.
4. `apply` returns `Outcome::NeedsPromotionChoice`.
5. Call `choose_promotion(Kind::King)`.
6. `legal_moves()` now contains `(0,5) -> (0,2)` (Black rook captures the White King).
7. Apply that capture:
   - `board[0][2]` becomes a Black rook.
   - `white_king` remains `Some((0,2))`.
   - The game does not end.

**Why the promotion move passed legality:** `legal_moves` simulates each candidate and checks the mover’s own king. Before the promotion, White has no king, so the simulation sees no king to protect. The King is created after the move, and `choose_promotion` never re-checks safety.

### Reachable path B — place a king next to the enemy king

`place_king` accepts any candidate pawn with no safety check, including a pawn adjacent to the enemy king.

**Verified reproduction:**

1. White’s first promotion auto-queens and asks to place Black’s King.
2. Place Black’s King at `(6,7)`.
3. Black’s first promotion auto-queens and asks to place White’s King.
4. Choose White’s pawn at `(5,7)`, directly beside Black’s King.
5. White is now in check from the adjacent Black King.
6. White’s `legal_moves()` includes `(5,7) -> (6,7)`, capturing the Black King.
7. After applying it, `black_king` still equals `Some((6,7))` while the board contains White’s King on that square.

### Root cause references

- Move generators allow King targets:
  - [`generate_piece`](dama-core/src/state.rs#L201-L215)
  - [`generate_king`](dama-core/src/state.rs#L353-L377)
  - [`generate_dama`](dama-core/src/state.rs#L381-L415)
- `apply_core` updates only the mover’s King pointer; it has no captured-King handling:
  - [`apply_core`](dama-core/src/state.rs#L729-L751)
- `choose_promotion` never checks safety:
  - [`choose_promotion`](dama-core/src/state.rs#L599-L617)
- `place_king` never checks safety:
  - [`place_king`](dama-core/src/state.rs#L619-L648)
- `check_terminal` relies on `legal_moves`/`is_in_check`, which rely on the stale pointer:
  - [`check_terminal`](dama-core/src/state.rs#L795-L806)
  - [`is_in_check`](dama-core/src/state.rs#L135-L137)

### Consequences

- The game can continue with one side having no king.
- `is_in_check` may report phantom checks or miss real ones.
- `legal_moves` may allow or reject moves based on a non-existent king.
- Checkmate/stalemate results can be wrong.
- The UI can highlight/allow a King capture because it trusts `legal_moves`.

### Suggested fix

1. **Forbid King captures in move generation** as a defensive invariant:
   - In `legal_moves`, drop any move whose `captured` piece is `Kind::King`.
   - Optionally add the same guard in each generator.
2. **Validate King creation:**
   - `choose_promotion(Kind::King)`: reject/refuse the choice if the resulting King would be in check.
   - `place_king`: reject squares that leave the new King in check; at minimum, reject squares adjacent to the enemy King.
3. Decide the intended rule for unsafe placements. If placing under attack is allowed, document it; either way, never allow a King to be captured, and keep all king pointers in sync if capture ever becomes legal.
4. Add regression tests for both paths above.

### Regression tests to add

- `king_promotion_into_attack_is_rejected`
- `king_cannot_capture_king`
- `king_capture_never_leaves_stale_king_pointer`
- `place_king_never_allows_adjacent_enemy_king`

### Fix applied (2026-11-30)

- `legal_moves` drops every move whose `captured` piece is `Kind::King`; a king can only be
  checkmated.
- New `GameState::promotion_choices(square)` returns Q/R/N plus King only when the player has none
  **and** the resulting king would not be in check (`would_be_in_check` probe).
  `choose_promotion` asserts the picked kind is in that set (so Pawn/Bishop are rejected too).
- `apply` filters first-promotion king-placement candidates through `would_be_in_check`; the UI
  shows the promotion buttons from `promotion_choices` instead of guessing from `king_of`.
- `place_king` asserts the square leaves the new king out of check.
- If every enemy pawn is attacked at the first promotion, no placement square is legal and the
  opponent stays kingless until their next promotion.
- Tests: `king_cannot_be_captured`, `king_placement_never_offers_an_attacked_pawn`,
  `promotion_choice_omits_king_on_an_attacked_square`, `promotion_into_check_cannot_be_chosen`,
  `place_king_rejects_an_attacked_square`. `promotion_to_king_registers_and_undo_clears_it` now
  uses a safe board (the opening position's rook on (0, 1) attacks the promotion square, which is
  exactly the bug).

---

## 2. Holding `Z` repeatedly undoes moves — P1

**Status: fixed (2026-11-30).** See *Fix applied* at the end of this section.

### What happens

`update` uses `i.key_pressed(Key::Z)`, `Key::R`, and `Key::Escape`:

- [`update` keyboard block](dama-ui/src/main.rs#L504-L527)

In egui 0.29, `InputState::key_pressed` explicitly **includes key-repeat events** (documented in the egui source, around lines 582–587). Holding `Z` therefore calls `undo()` every repeat frame and can rewind many moves, potentially the whole game.

`R` resets repeatedly (mostly harmless) and `Escape` closes repeatedly (harmless).

### Fix

Ignore repeat events for destructive shortcuts. For example:

```rust
let pressed_once = |i: &egui::InputState, key: egui::Key| {
    i.events.iter().any(|e| matches!(
        e,
        egui::Event::Key { key: k, pressed: true, repeat: false, .. } if *k == key
    ))
};
```

Then use `pressed_once(&i, egui::Key::Z)`, etc.

### Tests

- Add a UI-level (or extracted input-helper) test that a repeat event does not trigger undo.
- Manual check: hold `Z` for two seconds; only one move should be undone.

### Fix applied (2026-11-30)

- `dama-ui/src/main.rs`: new `pressed_once(input, key)` helper accepts only raw
  `egui::Event::Key { pressed: true, repeat: false, .. }`; the keyboard block drives `Z`, `R` and
  `Escape` from it.
- Test `key_repeat_does_not_fire_a_shortcut_twice` feeds a `RawInput` with `repeat: false` then
  `repeat: true` and asserts `[true, false]`.

---

## 3. `dama-core` accepts illegal promotion choices — P1

**Status: fixed (2026-11-30).** `choose_promotion` now rejects any kind not returned by
`promotion_choices` (covers Pawn, Bishop, and an unsafe King), and the promotion modal takes its
button set from the same method.

### What happens

The documented 2nd/4th/etc. promotion allows only **K / Q / R / N** (King only if the player has none; no Bishop, no Pawn). See [README rules](README.md#L60-L70).

The UI offers only the legal set:

- [`Phase::Promotion` choices](dama-ui/src/main.rs#L438-L444)

But `choose_promotion` only rejects a second King:

- [`choose_promotion`](dama-core/src/state.rs#L599-L617)

A library caller can pass `Kind::Pawn` or `Kind::Bishop`; the Pawn case leaves an immobile pawn on the last rank. The King case has an `assert!`, but Pawn/Bishop are accepted.

### Fix

Validate `kind` against the allowed set inside `choose_promotion`, preferably returning `Result` rather than panicking. Keep the UI filtering as a convenience, not the only enforcement.

### Tests

- `choose_promotion_rejects_pawn`
- `choose_promotion_rejects_bishop`
- `choose_promotion_accepts_queen_rook_knight`
- `choose_promotion_rejects_second_king` (already covered indirectly)

---

## 4. `apply` trusts the caller completely — P2

**Status: fixed (2026-11-30).** See *Fix applied* at the end of this section.

### What happens

`apply` does not verify that:

- the `Move` is in `legal_moves`;
- it is the side to move;
- `mv.piece` matches `board[mv.from]`;
- no promotion or king-placement decision is pending.

Reference: [`apply`](dama-core/src/state.rs#L540-L597).

The UI only passes moves from `legal_moves`, so current UI play is unaffected. But `dama-core` is documented as pure rules, and a library caller can corrupt state by passing an illegal move or calling `apply` during a pending decision.

### Fix

Pick one:

- Document the precondition clearly and add `debug_assert!` checks; or
- Add a checked `try_apply` returning `Result<Outcome, IllegalMove>`, and keep `apply` as an unchecked internal/UI path.

At minimum, assert in debug builds:
- `self.pending.is_none()`
- `mv.piece == board[mv.from]`
- `mv.piece.color == side_to_move()`
- the move exists in `legal_moves()` (expensive; maybe debug-only)

### Fix applied (2026-11-30)

Took the debug-assert option: `apply` now `debug_assert!`s no pending decision, the piece matching
`board[from]`, the mover being the side to move, and the move being in `legal_moves()` (the last
check is debug-only, so release builds pay nothing). Tests:
`apply_rejects_a_move_from_the_wrong_side`, `apply_rejects_an_illegal_move`,
`apply_rejects_a_move_while_a_decision_is_pending`.

---

## 5. `move_count` counts king-placement entries — P2

**Status: fixed (2026-11-30).** See *Fix applied* at the end of this section.

### What happens

`move_count` returns `history.len()`:

- [`move_count`](dama-core/src/state.rs#L146-L148)
- `history` includes `LogEntry::KingPlacement`: [`LogEntry`](dama-core/src/state.rs#L43-L53), pushed by `place_king` at [L637-L640](dama-core/src/state.rs#L637-L640)

Therefore one real move plus its king placement reports `2`. The game-over dialog uses `move_count() >= 2` to enable “Undo 2 moves”:

- [`can_undo_two`](dama-ui/src/main.rs#L456-L475)

The button can be enabled when only one real move exists, and `undo_moves(2)` then rewinds only one move.

### Fix

- Count only `LogEntry::Move` variants in `move_count`; or
- Rename the current method to `history_len` and add a real `move_count`.

Update the existing test that asserts `move_count() == 2` after one move + placement:

- [`undo_moves_skips_king_placement_side_effect`](dama-core/src/state.rs#L1215-L1234)

### Tests

- `move_count_ignores_king_placement`
- `game_over_undo_button_requires_two_real_moves`

### Fix applied (2026-11-30)

- `move_count` counts only `LogEntry::Move` entries, so a promotion plus its king placement
  reports `1`.
- The test that asserted `2` became `undo_moves_rewinds_a_promotion_and_its_placement_together`.
- New test `move_count_ignores_king_placement`.

---

## 6. Undoing a king placement strands the opponent kingless — P2

**Status: fixed (2026-11-30).** See *Fix applied* at the end of this section.

### What happens

When the last history entry is `KingPlacement`, `undo` restores the pawn and clears the king pointer, but does **not** restore the pending king-placement state and does **not** undo the promotion move:

- [`undo`](dama-core/src/state.rs#L650-L701)
- KingPlacement branch: [L692-L699](dama-core/src/state.rs#L692-L699)

After pressing `Z` right after choosing the opponent’s King:

- the promotion move remains (and `promotion_count` remains incremented);
- the opponent’s King disappears;
- the first-promotion “spawn opponent’s King” branch will not run again for that side;
- the opponent can only get a King later by choosing King at their 2nd/4th promotion.

The README describes `Z` as undoing one entry, including a promotion side effect:

- [README controls](README.md#L35-L40)

So this may be intentional. But it produces a position the rules cannot normally create, and it lets a player bypass the first-promotion King requirement.

### Fix options

Preferred: when undoing a `KingPlacement`, also undo the underlying promotion move (i.e. treat the whole promotion+placement as one undo unit).

Alternative: re-open the `NeedsKingPlacement` decision after undoing the placement, leaving the promotion in place.

If the current behaviour is kept deliberately, document it as an explicit exception and add a test.

### Tests

- `undo_after_king_placement_restores_pending_placement` or `undo_after_king_placement_undoes_promotion`
- `first_promotion_always_leaves_opponent_with_king_or_pending_choice`

### Fix applied (2026-11-30)

- Took the preferred option: `undo` restoring a `KingPlacement` also pops and rewinds the
  `LogEntry::Move` beneath it, using the new shared `rewind_move` helper. A promotion and its
  placement are one undo unit.
- `undo_moves` now simply calls `undo()` up to `moves` times; the same unit counting applies.
- Test `undo_after_king_placement_undoes_the_promotion` asserts board, turn, black kinglessness,
  promotion count and move count all return to the pre-promotion snapshot.
- README controls now describe the one-unit behaviour.

---

# Optimizations

## 7. Remove redundant dama one-step moves for Bishop/Queen/King — P3

**Status: fixed (2026-11-30).** See *Fix applied* at the end of this section.

`generate_piece` always calls `generate_dama`:

- [`generate_piece`](dama-core/src/state.rs#L201-L215)

For Bishop/Queen/King, the one-step diagonal moves from `generate_dama` duplicate moves already generated by:

- [`generate_bishop`](dama-core/src/state.rs#L311-L330)
- [`generate_king`](dama-core/src/state.rs#L353-L377)

The duplicates are then collapsed by the linear scan in `legal_moves`:

- [`legal_moves` dedupe](dama-core/src/state.rs#L174-L185)

The dedupe is still necessary for en passant vs. a plain dama step, but it is doing extra work for every Bishop/Queen/King.

**Fix:** split `generate_dama` into `generate_dama_step` and `generate_dama_jump`; call the step only for Pawn/Knight/Rook (and any other kind that does not already have diagonal one-step movement), and the jump for all kinds.

**Impact:** fewer candidates to simulate; simpler dedupe. Low risk.

### Fix applied (2026-11-30)

`generate_dama` split into `generate_dama_step` and `generate_dama_jump`. The step runs only for
Pawn/Knight/Rook; Bishop/Queen/King rely on their own generators, which already emit the diagonal
step. The jump runs for every kind. The dedupe stays for en passant vs. a plain pawn dama step.

---

## 8. Avoid cloning full history in `simulate` — P3

**Status: fixed (2026-11-30).** See *Fix applied* at the end of this section.

Every candidate move is tested by cloning the whole `GameState`:

- [`legal_moves` filter](dama-core/src/state.rs#L159-L166)
- [`simulate`](dama-core/src/state.rs#L753-L757)

`GameState` includes the growing `history: Vec<LogEntry>`, pending state, and promotion logs. A long game makes each `legal_moves` call copy the entire history once per candidate.

**Fix:** use a lightweight simulation position containing only:
- board,
- `white_king` / `black_king`,
- `white_to_move`,
- `en_passant`.

Or apply/revert on a scratch board instead of cloning the whole state.

**Impact:** scales better with game length; no rule changes.

### Fix applied (2026-11-30)

New private `GameState::scratch()` builds a bare position — board, king pointers, side to move,
en passant; empty history, pending decision and promotion logs. `simulate` and
`would_be_in_check` use it, so a candidate scan copies no game history.

---

## 9. Eliminate double legal-move generation per move — P3

**Status: fixed (2026-11-30).** See *Fix applied* at the end of this section.

`apply` calls `check_terminal`, which calls `legal_moves`:

- [`apply`](dama-core/src/state.rs#L540-L597)
- [`check_terminal`](dama-core/src/state.rs#L795-L806)

Then the UI immediately calls `legal_moves` again in `enter_playing`:

- [`enter_playing`](dama-ui/src/main.rs#L117-L123)

So each move generates/simulates all legal moves twice.

**Fix options:**
- Return the legal-move list from `apply` (e.g. `Outcome::Continue { legal: Vec<Move> }`), or
- Add a cached legal-move list on `GameState`, invalidated by apply/undo, or
- Add `apply_with_legal_moves` for the UI.

**Impact:** roughly halves move-generation work during play.

### Fix applied (2026-11-30)

Took the first option: `Outcome::Continue { legal: Vec<Move> }`. `check_terminal` generates the
list once and hands it back; `DamaApp::handle_outcome` installs it directly into
`Phase::Playing`, so a normal move no longer regenerates. `enter_playing` still serves reset and
undo, where no outcome exists. Tests matching `Outcome::Continue` were updated.

---

## 10. Remove dead pin/check machinery — P3

**Status: fixed (2026-11-30).** See *Fix applied* at the end of this section.

`pins_and_checks_for` returns `(bool, Vec<Pin>, Vec<Check>)`:

- [`pins_and_checks_for`](dama-core/src/state.rs#L419-L536)

Only the boolean is consumed:

- [`is_in_check`](dama-core/src/state.rs#L135-L137)
- [`legal_moves` filter](dama-core/src/state.rs#L159-L166)
- [`check_terminal`](dama-core/src/state.rs#L795-L806)

The `pins`/`checks` vectors and the public `Pin`/`Check` type aliases are dead. Returning just `bool` simplifies the code and avoids unnecessary bookkeeping. If a future threat API needs pins/checks, expose them separately.

### Fix applied (2026-11-30)

`pins_and_checks_for` became `king_is_attacked(side) -> bool`; the `Pin`/`Check` aliases were
deleted. A ray now stops at the first occupied square (an ally blocks regardless), which is all the
boolean needs; `check_detection_respects_blockers` and the checkmate/dama-jump-check tests stay green.

---

## 11. Smaller performance / cleanup items

- `legal_moves` dedupe is **O(n²)** ([state.rs](dama-core/src/state.rs#L174-L185)); with only ~50 moves it is not a bottleneck, but a sort/hash or removing redundant moves (item 7) makes it cheaper.
- `draw_board` calls `is_in_check` for both colors every frame ([main.rs](dama-ui/src/main.rs#L290-L291)), even during game-over/promotion phases. Compute only on state change or only when a king exists.
- Unused public helpers/types: `Move::simple` ([moves.rs](dama-core/src/moves.rs#L20-L22)), `Color::char`, `Kind::char` ([piece.rs](dama-core/src/piece.rs#L18-L20), [L40-L42)). The `Pin`/`Check` aliases were removed with §10.

---

# Minor UX / polish

- **Cannot deselect by clicking the selected piece.** Clicking it again just re-selects it ([main.rs](dama-ui/src/main.rs#L194-L205)). Toggle to `None` when the same square is clicked. — **fixed 2026-11-30**: `handle_click` now toggles the selection off.
- **Own pieces have no pointing-hand cursor.** `actionable` only covers move targets, capture victims, and king candidates ([main.rs](dama-ui/src/main.rs#L395-L401)). — **fixed 2026-11-30**: own pieces get the hand while in `Phase::Playing`.
- **Raw tuple coordinates are shown to users.** “last: (6, 1) → (4, 1)” and the promotion prompt use `{:?}` tuples ([main.rs](dama-ui/src/main.rs#L247), [L428-L435)); algebraic notation (e.g. `b2–b4`) would be clearer. — **fixed 2026-11-30**: `square_name` now renders `last: b2–b4` and the promotion prompt.
- **No cancel path for the promotion modal.** While `Phase::Promotion` is active, `Z` is ignored ([main.rs](dama-ui/src/main.rs#L131-L142)). Only choosing a piece, `R`, or quitting works. — **fixed 2026-11-30**: the modal has a *Take back move* button and `Z` undoes the pending move (also during king placement).
- **No draw rules beyond stalemate.** Threefold repetition, the 50-move rule, and insufficient material are not implemented. This may be intentional, but it should be documented. — intentionally not implemented: a new feature, out of scope for this review.
- **No confirmation for reset/quit.** `R` and `Esc` immediately reset/close ([main.rs](dama-ui/src/main.rs#L504-L527)). Not necessarily a bug, but combined with key-repeat it is easy to trigger accidentally. — intentionally not implemented; key-repeat is already ignored, and a confirmation dialog would be a new lifecycle.
- **Missing `LICENSE` file.** The README says Apache-2.0, but the repository root has no license text. Add the Apache-2.0 `LICENSE` and any required NOTICE for the upstream project. — **fixed 2026-11-30**: canonical Apache-2.0 `LICENSE` added; the upstream repository is Apache-2.0 and ships no `NOTICE`, so none is required. Both crates declare `license = "Apache-2.0"` in their `Cargo.toml`.
- **Starting position asymmetry.** Black rooks are on b8/h8 while White rooks are on a1/g1. This matches the original Python project’s board, so it is likely intentional, but note it if symmetric setup was expected. — left as-is to stay faithful to the original.

---

# Suggested fix order (checklist)

- [x] **P0:** Block King captures; validate `choose_promotion(King)` and `place_king` safety; add regression tests. — done 2026-11-30.
- [x] **P1:** Ignore key-repeat events for `Z`/`R`/`Esc`. — done 2026-11-30.
- [x] **P1:** Enforce legal promotion kinds in `dama-core`. — done 2026-11-30 (same change as P0).
- [x] **P2:** Add `apply` validation (or documented checked API). — done 2026-11-30 (debug asserts).
- [x] **P2:** Make `move_count` count only real moves; fix game-over undo enablement. — done 2026-11-30.
- [x] **P2:** Fix undo of `KingPlacement` so it either undoes the promotion or re-opens the placement choice. — done 2026-11-30 (undoes the promotion).
- [x] **P3:** Remove redundant dama one-step generation; simplify dedupe. — done 2026-11-30.
- [x] **P3:** Replace full-`GameState` simulation clones with a lightweight position. — done 2026-11-30.
- [x] **P3:** Avoid double legal-move generation between core and UI. — done 2026-11-30.
- [x] **P3:** Remove dead pins/checks; clean up unused helpers. — pins/checks done 2026-11-30; `Move::simple`, `Color::char`, `Kind::char` remain as third-party API affordances.
- [x] **Polish:** selection toggle, cursor, algebraic notation, cancel path, license. — done 2026-11-30.
- [x] **CI:** `.github/workflows/ci.yml` runs fmt, clippy and nextest on `windows-latest`. — added 2026-11-30; its commands pass locally under Rust 1.100 (the first run caught new `needless_range_loop` lints in 1.100, now fixed).
- [ ] **Draw rules, reset/quit confirmation** — intentionally out of scope (new feature / not a bug).

---

# Verification notes

- Review-time: `cargo test --workspace` — **25 passed, 0 failed**.
- Current working tree (2026-11-30): `cargo nextest run --workspace` — **40 passed, 0 skipped**
  (30 dama-core, 10 dama-ui);
  `cargo clippy --workspace --all-targets -- -D warnings` — clean;
  `cargo fmt --all -- --check` — clean.
- Temporary randomized test run (removed afterward):
  - ~25,000 plies of random legal play, with apply → undo → re-apply round-trips.
  - Undo restored the exact `GameState` debug representation every time, except where the King-capture bug corrupted state.
  - Kings’ board positions matched `white_king`/`black_king` until a King was captured.
- Temporary independent check-detection test (removed afterward):
  - Compared `GameState::is_in_check` against a separate attack detector over ~16,000 positions from legal random play.
  - No mismatches found.
- Working tree was clean after removing the temporary probes; no repository files were modified for this review.

---

# Appendix — minimal reproduction recipes

These reproduce the pre-fix behaviour; A and B are now blocked by the guards above and are kept as
regression recipes.

## A. Promote to King into an attacked square

```text
White: no king, promotion_count(White) == 1
White pawn at (1,2)
Black rook at (0,5)
(0,3) and (0,4) empty
Black king somewhere safe

1. Apply (1,2) -> (0,2) promotion.
2. choose_promotion(Kind::King).
3. legal_moves() includes Black (0,5) -> (0,2).
4. Apply that capture.
5. Observe: white_king is still Some((0,2)); board[0][2] is a Black rook.
```

## B. Place a king next to the enemy king

```text
1. White's first promotion auto-queens; place Black's King at (6,7).
2. Black's first promotion auto-queens; place White's King at (5,7).
3. White to move; White's King is adjacent to Black's King.
4. legal_moves() includes (5,7) -> (6,7), capturing the Black King.
5. Apply it; black_king remains Some((6,7)).
```

## C. Key repeat

```text
1. Play a few moves.
2. Hold Z for two seconds.
3. Observe multiple undos (one per key-repeat event).
```

## D. Game-over undo enablement

```text
1. Reach a position with one real move plus a KingPlacement history entry.
2. Check mate/stalemate.
3. Game over dialog enables “Undo 2 moves” although only one real move exists.
4. undo_moves(2) rewinds one move and returns to the start.
```

---

# Second review — 2026-11-30

**Scope:** same workspace at HEAD `c8c8e1b`; full re-read of `dama-core/src/state.rs` (1,495 lines),
`dama-ui/src/main.rs` (851), both manifests and `README.md`.
**Method:** inspection plus differential testing against an independently written rules model. No
production file changed for the review; the temporary probes were removed afterward.
**Result:** **no new rule or logic bug found in `dama-core`**. The findings below are low-severity UI
gaps, coverage holes, design/CI hygiene, optimizations that measurement shows are unnecessary, and
the feature list.

## Verification performed

- `cargo nextest run --workspace` (Rust 1.100): **40 passed, 0 skipped**; clippy `-D warnings` clean;
  `cargo fmt --all -- --check` clean.
- **Differential test** (temporary): an independent move generator written from the README rules —
  its own attack detection (including dama-jump geometry), king-capture filter and from/to dedupe —
  compared against `GameState::legal_moves` (from, to, piece, captured, is_promotion) and
  `is_in_check` at every position. 10 random games × ≤300 plies: **no mismatch**.
- **Randomized invariants** (temporary): 25 games × ≤400 plies through the public API (promotion and
  king placement resolved): exactly one tracked king per colour, no legal move captures a king, the
  mover is never in check after its own move, and undo-all restores board, turn, kings, en passant,
  move count and promotion logs. **Passed.**
- **Performance** (release build, temporary probe): `legal_moves()` ≈ **1.5 µs** at the start
  position, ≈ **1.9 µs** midgame (39 moves); clone + generate + apply ≈ **3.8 µs** — roughly
  250,000 moves/s.

## New findings (all low impact)

| # | Finding | Impact | Effort |
|---|---|---|---|
| 12 | Game-over status bar still says "X to move" | Low | Low |
| 13 | No take-back control in the king-placement decision | Low | Low |
| 14 | First promotion with zero enemy pawns leaves the opponent kingless forever | Low | Low–Medium |
| 15 | `GameState` fields are public; `apply` validates with `debug_assert!` only | Low (library API) | Medium |
| 16 | Untested branches: auto-Bishop, `Stalemate`, dama-jump promotion, kingless path, UI game-over undo/reset, placement take-back | Low | Low |
| 17 | Dead public affordances: `Color::char`, `Kind::char`, `Move::simple` | Low | Low |
| 18 | No MSRV / floating CI toolchain | Low–Medium | Low |
| 19 | CI does not cache the cargo registry | Low | Low |
| 20 | README formatting artifacts | Low | Low |

12. **Game-over status line is stale.** `draw_status` (`dama-ui/src/main.rs:217`) has no `Phase::GameOver`
   arm, so behind the modal it still paints "● {side} to move / last: … / Z undo · R reset · Esc
   quit". Add an early return with "Game over" + the last move.
13. **No take-back in the king-placement decision.** The promotion modal has *Take back move*; the
   `KingPlacement` hint (`dama-ui/src/main.rs:226`) says only "Choose a highlighted {side} pawn"
   although `Z` already undoes there. Add the same button and mention `Z`.
14. **The opponent can stay kingless permanently.** On the first promotion, if the opponent has no
   pawn on the board, `apply` finds no placement candidate (`dama-core/src/state.rs:599`) and the
   game continues with a side that has no king, so neither side can be checkmated afterwards. The
   code documents this; it is rare but reachable in a long game. Options: allow placing the king on
   any empty safe square, or drop the placement requirement when no pawn exists.
15. **Public mutable state, debug-only validation.** `GameState` fields are `pub` and `apply` checks
   legality with `debug_assert!`, so release consumers can silently corrupt invariants. Unreachable
   from this workspace (the UI only reads); reconsider if the crate is ever published: `pub(crate)`
   fields with read-only accessors, or a checked constructor.
16. **Coverage holes.** No tests for: 3rd/even promotion → auto-Bishop, `Outcome::Stalemate`, a pawn
   promoting via a dama jump, the empty-candidate kingless path (#3), UI game-over undo/reset, and
   taking back out of `KingPlacement` with `Z`.
17. **Dead public affordances.** `Color::char` (`dama-core/src/piece.rs:18`), `Kind::char`
   (`dama-core/src/piece.rs:37`) and `Move::simple` (`dama-core/src/moves.rs:19`) are used by tests
   only. Harmless; remove when the public surface is slimmed.
18. **No MSRV, floating CI toolchain.** CI uses `stable`; the 1.99 → 1.100 `needless_range_loop` break
   already bit once. Add `rust-version` to both manifests and pin the CI toolchain (or add an MSRV
   job).
19. **CI does not cache.** Every run re-downloads the registry and recompiles eframe.
   `Swatinem/rust-cache` would turn that several-minute build into seconds on unchanged deps.
20. **README artifacts.** Stray `⚙` (line 41), `↕▾` in the control-table header (line 33), malformed
   layout tree (lines 9–21), stray blank fence (line 11). Documentation only.

## Optimizations (measured, not worth doing yet)

- `legal_moves` dedupe is O(n²) in the move count, but the whole call is 1.9 µs at 39 moves; revisit
  only if branching grows.
- `simulate` copies a 128-byte board per candidate; at 1.9 µs per position a make/unmake refactor
  buys nothing.
- Debug builds call `legal_moves` twice per `apply` (validation + `check_terminal`); release builds
  pay it once. Acceptable.
- `draw_board` calls `is_in_check` twice per frame — trivial, but caching on state change removes it.
- Release profile: `codegen-units = 1` and `strip = true` would shave binary size; eframe default
  features could be trimmed (`default-features = false, features = ["glow", "default_fonts"]`) —
  verify on Windows before adopting.

## Feature recommendations (ranked)

1. **Draw detection** — 50-move rule, threefold repetition, insufficient material. Closes the
   ruleset, core-only, medium effort; fits the existing `Outcome` with one new UI dialog branch.
2. **Move list panel with algebraic notation** — low–medium effort; `square_name` and `history`
   already carry everything. Biggest UX win per line.
3. **FEN/PGN import-export or a position editor** — medium effort; reproducibility, bug reports, and
   rule tests from known positions. Biggest long-term value for a rules project.
4. **Computer opponent** — alpha-beta over the pure core; the measured ~250k moves/s makes depth 3–4
   with material + mobility a reasonable first version. Medium–high effort.
5. **Board coordinates + board flip** — low effort, helps both players at one screen.
6. Move animation/sound — low value; skip until the above exist.

