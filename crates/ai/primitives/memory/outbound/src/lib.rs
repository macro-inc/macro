#![recursion_limit = "256"]
//! Part of `memory`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The memory tool's startup configuration, read from the environment.
pub mod config;
pub mod generator;
pub mod jev_judge;
mod pg_composed_memory;
pub mod pg_memory_repo;
