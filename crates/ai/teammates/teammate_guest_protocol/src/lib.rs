//! The protocol between agent_harness_service and the teammate guest daemon
//! on an agent teammate's computer: the commands the harness sends, the
//! frames the guest answers with, and the runtime types both sides share.
//! Design: `docs/design/teammates-control-plane.md` ("The teammate guest
//! daemon"). Kept to serde, strum and url so the daemon's build stays small.
#![deny(missing_docs)]

pub mod browser;
pub mod command;
pub mod frame;
pub mod runtime;

#[cfg(test)]
mod test;
