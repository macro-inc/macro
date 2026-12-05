#![deny(missing_docs)]
//! Part of `codex_cloud_agents`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Cloud transport and persistence adapters.

pub mod openai;
#[cfg(feature = "postgres")]
pub mod postgres_journal;
