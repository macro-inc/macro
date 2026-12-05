#![deny(missing_docs)]
//! Part of `agent_mailbox`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Adapters for the agent mailbox ports.

pub mod broker;
pub mod computer_wake;
pub mod deadsimple;
pub mod pg;
pub mod rollout;
