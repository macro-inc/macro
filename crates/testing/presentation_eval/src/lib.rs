//! An evaluation of AI presentation edits: cases (a deck, an instruction,
//! expectations), deterministic checks over the edited deck, golden replays,
//! and the runner that drives the production Code Mode tools against a stub
//! of the presentation routes. See `README.md`.
#![deny(missing_docs)]

pub mod cases;
pub mod checks;
pub mod code;
pub mod host;
pub mod judge;
pub mod labels;
pub mod replay;
pub mod run;
pub mod stub;
