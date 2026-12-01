//! Pure game rules for Dama-Chess. No I/O, no UI, no external deps.
//!
//! The public API is `GameState` (built by `new` or the trusted `from_board`) plus
//! `apply` / `choose_promotion` / `promotion_choices` / `place_king` / `undo` and
//! the read-only accessors. Fields are crate-private; everything else is an
//! implementation detail and can change freely.

#![forbid(unsafe_code)]

pub mod moves;
pub mod piece;
pub mod state;

pub use moves::{Move, Square};
pub use piece::{Color, Kind, Piece};
pub use state::{DrawReason, GameState, Outcome};
