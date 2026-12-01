//! The supervisor's decisions for an agent teammate's container, kept free
//! of the engine so they are tested alone (docs/design/teammate-runtime.md,
//! *Lifecycle*). The boot plan itself (rolling the code back after failed
//! boots) stays `start-agent`'s, the same on a Macro computer and in the
//! container.
//!
//! - [`exit`]: the one exit-code table.
//! - [`policy`]: what the supervisor does after each exit.
//! - [`replacement`]: how a new image release is tried, and rolled back to
//!   the previous one.

pub mod exit;
pub mod policy;
pub mod replacement;
