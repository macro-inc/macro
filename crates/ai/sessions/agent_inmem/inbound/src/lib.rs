// The skill service's listing future, laid out inside a turn, needs more than
// the default query depth with production adapters.
#![recursion_limit = "256"]
#![deny(missing_docs)]
//! Part of `agent_inmem`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters exposed to the in-memory agent's model.

pub mod ask_user;

pub mod rig_engine;
