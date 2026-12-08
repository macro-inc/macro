#![deny(missing_docs)]
//! Suggestions: each person's feed of proactive suggestions, written and managed
//! by hidden generation sessions through tools (`macro.suggestions.*`), and read
//! and acted on by the person.
//!
//! What a suggestion is, the rules a generation session's writes must pass, and
//! the service that applies them.

pub mod check;
pub mod item_mentions;
pub mod lifecycle;
pub mod model;
pub mod ports;
pub mod prompt;
pub mod resolution;
pub mod run;
pub mod service;
pub mod topic;
