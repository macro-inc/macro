#![recursion_limit = "256"]
//! Part of `memory`: the domain: models, ports and services. No I/O.

pub mod models;
pub mod ports;
pub mod service;

pub use ports::{Memory, MemoryError, MemoryRecord, MemoryRepo, MemoryService, Result};
