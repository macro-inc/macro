#![deny(missing_docs)]
//! Initiatives: a named grouping of tasks, following the hexagonal architecture
//! pattern.
//!
//! This crate owns initiative lifecycle and assignment policy.
//!
//! Domain layer for initiatives.

pub mod activity;
#[cfg(feature = "ports")]
pub mod assignees;
pub mod events;
#[cfg(feature = "ports")]
pub mod history;
#[cfg(feature = "ports")]
pub mod lookup;
pub mod models;
#[cfg(feature = "ports")]
pub mod ports;
pub mod reads;
#[cfg(feature = "ports")]
pub mod resources;
#[cfg(feature = "ports")]
pub mod service;
