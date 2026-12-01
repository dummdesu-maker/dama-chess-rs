# AGENTS.md

Guidance for coding agents in this repository. Read it before the first action.

## Always use token-diet

**Every** coding, debugging, and Q&A task in this repo runs under the **token-diet** skill. Load it
before you act (`skill` tool, or read `.dsh/skills/token-diet/SKILL.md`). Always-on: no exceptions,
no per-task opt-out. The skill is authoritative; its rules in short:

- **Prose** — answer or diff first. No greetings, filler, play-by-play, or post-edit recap. Keep
  paths, symbols, commands, and errors exact.
- **Code** — reuse what exists, then stdlib/platform, then the smallest flat implementation. No
  speculative abstraction, wrapper, option, or new dependency. Never cut validation, error
  handling, type safety, or security.
- **Context** — search with `rg`/grep and read only relevant line ranges; never dump whole large
  files or noisy logs; patch with targeted edits, not rewrites.

## What this is

Rust port of [marckoxx/Dama-Chess](https://github.com/marckoxx/Dama-Chess): chess + checker-style
"dama" moves, with the Python original's terminal prompts replaced by in-window egui dialogs.
`README.md` documents the rules and the bugs fixed relative to the original.

## Commands

| Task | Command |
|---|---|
| Test everything | `cargo nextest run --workspace` |
| Lint | `cargo clippy --workspace --all-targets` |
| Format | `cargo fmt --all` |
| Run the game | `cargo run --release -p dama-ui` |

55 tests: 40 in `dama-core`, 15 in `dama-ui`. The first build compiles egui/eframe (~1–3 min);
later builds are fast. `target/` is ignored; `Cargo.lock` is tracked on purpose (this workspace
ships a binary).

**Agents run the suite with nextest, always:** `cargo nextest run --workspace`. Do not substitute
plain `cargo test` for it — if nextest is missing, install it (`cargo install cargo-nextest --locked`)
and use the fallback only while that install runs. nextest does not run doctests; this workspace has
none (`cargo test --workspace --doc` if they are ever added).

## Layout

- `dama-core/src/piece.rs` — `Color`, `Kind`, `Piece`; the Python `"--"` sentinel is `Option<Piece>`.
- `dama-core/src/moves.rs` — `Square = (usize, usize)` and the self-describing `Move`.
- `dama-core/src/state.rs` — `GameState`: board, turn, move generation, check, apply/undo,
  promotion and king-placement outcomes.
- `dama-core/src/state/tests.rs` — all core tests; a child module of `state`, so private items
  stay reachable.
- `dama-ui/src/main.rs` — `DamaApp`, board painting, clicks, modals, keyboard.
- `dama-ui/src/tests.rs` — all UI tests; a child module of the binary crate.
- `CODE_REVIEW.md` — open code-review findings; `CODE_REVIEW_FIXED.md` — archive of fixed findings.

## Invariants

- **`dama-core` is pure rules**: no I/O, no external dependencies, no egui types. The UI never
  re-implements a rule.
- Coordinates are `(row, col)` with row 0 = Black's back rank (rank 8), col 0 = file a; White moves
  toward row 0. The UI shows algebraic names (`b2`) through `square_name`; internal code uses the
  raw tuples.
- `Move::captured` stores the victim **and its square** — not `to` — because dama jumps and en
  passant land on an empty square, and `undo` replays history with no other state.
- Legality = generate candidates, simulate each, drop moves leaving the mover's king in check, then
  collapse duplicate `from/to` (a capture strictly dominates the plain step). Pins fall out of the
  simulation; there is no separate pin parameter.
- Kings are never captured or created in check: `legal_moves` drops King captures,
  `promotion_choices` hides King when the square is attacked, and `place_king` rejects attacked
  and unoffered squares. A first promotion with no safe enemy pawn still spawns the king on a safe
  empty square, so no side stays kingless.
- `GameState` fields are crate-private. `from_board(board, to_move)` is the trusted constructor for
  positions; it tracks kings but validates nothing, so the board must already be a legal position.
- `GameState::history` is the truth for undo. Outcomes that need input
  (`NeedsPromotionChoice`, `NeedsKingPlacement`) leave `pending` set until
  `choose_promotion` / `place_king` resolves it. `undo` treats a promotion and its king placement
  as one unit and restores a converted pawn or clears the square the new king took; `move_count`
  counts played moves only (placements are not moves).
- Draw detection runs after mate/stalemate: insufficient material (K vs K, one minor, or two
  same-coloured bishops), then 100 quiet half-moves (a pawn move or capture resets the count), then
  threefold repetition (history replayed with `undo`; king-placement entries are skipped, king
  tracking and promotion counts are part of the position). Each returns `Outcome::Draw { reason }`.
- The UI holds a `Phase` (`Playing` / `Promotion` / `KingPlacement` / `GameOver`); state and rules
  stay in core.
- Both crates carry `#![forbid(unsafe_code)]`; `dama-core` has no dependencies.
- Public core surface: `GameState` (`new`, `from_board`) plus `apply`, `choose_promotion`,
  `promotion_choices`, `place_king`, `undo` and the read-only accessors (`board`, `en_passant`,
  `side_to_move`, `king_of`, `promotion_count`, `move_count`). Everything else may change freely.

## Known open defects

None as of 2026-12-01. The second review's four low-impact findings (#12 stale game-over status
line, #13 take-back in the king-placement decision, #14 permanently kingless opponent, #15 public
mutable state) are fixed; their notes and tests are in `CODE_REVIEW_FIXED.md` § *Fourth pass*.
Check the code before trusting an old note.

`CODE_REVIEW_FIXED.md` archives everything closed: the #1–#10 backlog (king captures, key-repeat
shortcuts, illegal promotion kinds, unvalidated `apply`, `move_count` counting placements, undo of
a king placement, P3 performance), the UX polish, the Apache-2.0 `LICENSE` and CI, the
maintainability pass (#16–#20: coverage holes, dead helpers, MSRV/CI pinning, CI cache, README
artifacts; test modules split out of the two source files; `#![forbid(unsafe_code)]`), and #12–#15.
Draw rules are implemented (see Invariants); reset/quit confirmation is still not, by choice.

Repo level: `cargo fmt --check` passes, `LICENSE` is the Apache-2.0 text the README claims, and
`.github/workflows/ci.yml` runs fmt/clippy/nextest on `windows-latest` with Rust pinned to `1.100.0`
and cargo caching via `Swatinem/rust-cache`. Both manifests declare `rust-version = "1.99"`, the
local stable; CI's pinned toolchain is newer, so a change must pass on both. GitHub's own run after
this change was not observed locally (no `gh` CLI).

## Commits and pushes

- **Commit and push every turn.** At the end of each turn, stage the files you changed, commit
  with a message that names the change, and push to the current branch's upstream (`git push`).
  A turn with no tracked-file changes has nothing to commit; still push any unpushed commits.
- Commit only what the task owns: source, tests, docs, config. **Never commit `.dsh/`** — it is
  agent-local session state and is in `.gitignore`.
- If the push fails (no remote, no credentials, offline), commit anyway, report the failure and
  the exact command, and do not silently skip it.
- Never rewrite published history (`--force`, amending pushed commits) unless the user asks.

## Change rules

- Fix the root cause once in the shared code; grep every caller before editing.
- Every rules fix ships with a regression test. Core tests live in `dama-core/src/state/tests.rs`;
  UI tests in `dama-ui/src/tests.rs`, and either drive `handle_click` or paint into a headless
  `egui::Context` and assert on emitted shapes.
- No new dependency if stdlib or an existing crate can do it; no new features (draw rules, engine,
  settings) unless asked.
- Keep the UI's phase model intact: resolve a click, then mutate `GameState`, never the reverse.
- Before claiming done, run `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets`,
  and `cargo fmt --all -- --check`, and state what you ran.
