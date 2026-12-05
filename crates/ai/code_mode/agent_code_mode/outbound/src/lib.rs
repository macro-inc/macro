#![deny(missing_docs)]
//! Part of `agent_code_mode`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Implementations of the code-mode capabilities.

pub mod postgres;
pub mod reviews;
pub mod turns;
