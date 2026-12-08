#![deny(missing_docs)]
//! Part of `agent_git`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters.

pub mod bare_repo_store;
pub mod git_http_backend;
pub mod pg_repo_repository;
pub mod push_rate_limiter;
pub mod repo_directories;
pub mod team_admins;

#[cfg(feature = "client")]
pub mod client;
