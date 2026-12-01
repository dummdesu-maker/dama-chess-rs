# Dama-Chess Rust — Code Review (open findings)

**Reviewed:** HEAD `c8c8e1b` (second review, 2026-11-30).  
**Status:** open findings only. The first review's items (#1–#10), the UX polish, `LICENSE` and CI
are fixed and archived in [CODE_REVIEW_FIXED.md](CODE_REVIEW_FIXED.md).

---

## Review basis — 2026-11-30 (second review)

**Scope:** workspace at HEAD `c8c8e1b`; full re-read of `dama-core/src/state.rs` (1,495 lines),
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

## Open findings (all low impact)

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
   promoting via a dama jump, the empty-candidate kingless path (#14), UI game-over undo/reset, and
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

