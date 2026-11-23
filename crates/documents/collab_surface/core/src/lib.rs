#![deny(missing_docs)]
//! Collaborative surface models, parent-derived policy, lifecycle services, and tokens.
//! Storage, initialization and HTTP adapters live in sibling crates.

pub mod models;
#[cfg(feature = "ports")]
pub mod ports;
#[cfg(feature = "ports")]
pub mod service;
#[cfg(feature = "ports")]
pub mod token;
