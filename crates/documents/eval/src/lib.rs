//! An evaluation of AI presentation edits: cases (a deck, an instruction,
//! expectations), deterministic checks over the edited deck, golden replays,
//! and the runner that drives the production presentation tools. See
//! `README.md`.
#![deny(missing_docs)]

pub mod cases;
pub mod checks;
pub mod host;
pub mod judge;
pub mod labels;
pub mod replay;
pub mod run;
