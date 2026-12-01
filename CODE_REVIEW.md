# Dama-Chess Rust — Code Review (open findings)

**Reviewed:** HEAD `c8c8e1b` (second review, 2026-11-30); maintainability pass and findings
#12–#15 fixed 2026-12-01.
**Status:** no open findings. Earlier reviews and the maintainability pass are closed and archived in
[CODE_REVIEW_FIXED.md](CODE_REVIEW_FIXED.md).

---

## Review basis — 2026-11-30 (second review)

**Scope:** workspace at HEAD `c8c8e1b`; full re-read of `dama-core/src/state.rs` (1,495 lines),
`dama-ui/src/main.rs` (851), both manifests and `README.md`. Both source files have since been split
(test modules moved to `dama-core/src/state/tests.rs` and `dama-ui/src/tests.rs`); line references
below are still valid in the production files.
**Method:** inspection plus differential testing against an independently written rules model. No
production file changed for the review; the temporary probes were removed afterward.
**Result:** **no new rule or logic bug found in `dama-core`**. The findings below are low-severity UI
gaps, coverage holes, design/CI hygiene, optimizations with measured outcomes (below), and the
feature list.

## Verification performed

- `cargo nextest run --workspace`: **50 passed, 0 skipped** (36 `dama-core`, 14 `dama-ui`); clippy
  `-D warnings` clean; `cargo fmt --all -- --check` clean. Re-run on the local stable (1.99.1) and on
  the CI-pinned 1.100.0 toolchain.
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
  250,000 moves/s. The optimization pass of 2026-12-01 took ~15 % off `legal_moves` (below).

## Maintainability pass (2026-12-01, closed)

Test modules split out of `state.rs` / `main.rs`; dead `Color::char`, `Kind::char` and
`Move::simple` removed; `#![forbid(unsafe_code)]` on both crates; `rust-version = "1.99"` declared
while CI pins 1.100.0; cargo caching added; README artifacts fixed; the six missing regression tests
added (#16). Details in the archive.

## Open findings

None as of 2026-12-01. Findings #12–#15 (stale game-over status line, no take-back in the
king-placement decision, permanently kingless opponent, public mutable state) are fixed; fix notes and
tests are in [CODE_REVIEW_FIXED.md](CODE_REVIEW_FIXED.md) § *Fourth pass*. Re-check the code before
trusting an old note.

## Optimizations (2026-12-01 pass)

| Item | Outcome |
|---|---|
| `legal_moves` dedupe O(n²) | **Landed.** Sort by `(from, to, captured.is_none())` then `dedup_by_key`: O(n log n), no allocation, capture-first. Same-profile A/B (release, best of 3): **1.49 → 1.25 µs** at the start position and **2.00 → 1.71 µs** midgame (41 moves), ~15 % off the hot path. The 50 tests pass; move order is now by square, and nothing depends on the old order. |
| `simulate` board copy | **Rejected.** `scratch()` already drops history/promotion logs; the remaining 128-byte board copy is inside the measured 1.3–1.8 µs per position. |
| Debug double `legal_moves` | **Rejected.** Debug-only; that validation is the safety net behind `apply`'s private fields. |
| `draw_board` `is_in_check` ×2 | **Rejected.** egui repaints on input or an explicit repaint, so caching would add invalidation plumbing for a sub-microsecond saving. |
| Release profile | **Landed.** `codegen-units = 1` + `strip = true`: `dama-chess.exe` **4,804,782 → 4,121,088 bytes (−14 %)**, tests unchanged. |

`eframe` feature trim: **rejected** — on Windows `accesskit` (native accessibility) is compiled, while
`x11`/`wayland` are target-gated and absent from the Windows graph (`cargo tree`), so
`default-features = false` would only cost accessibility or break Linux builds.

After the pass, a release `legal_moves()` is ≈1.3 µs at the start position and ≈1.8 µs midgame
(±6 % between runs on this host).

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