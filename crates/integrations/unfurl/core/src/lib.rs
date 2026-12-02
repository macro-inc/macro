#![deny(missing_docs)]
//! Hexagonal crate for the URL unfurl feature.
//!
//! - `domain` — pure models, ports, and service logic (no I/O deps).
//! - `inbound` — HTTP / tool adapters that drive the domain.
//! - `outbound` — concrete adapters the domain drives (e.g. the reqwest-backed
//!   meta-tag fetcher).
//!
//! Domain layer for the unfurl crate.

pub mod favicon;
pub mod models;
pub mod url_parsers;

#[cfg(feature = "ports")]
pub mod ports;
#[cfg(feature = "ports")]
pub mod service;
