#![deny(missing_docs)]
//! Initiatives: a named grouping of tasks, following the hexagonal architecture
//! pattern.
//!
//! This crate owns initiative lifecycle and assignment policy.
//!
//! Domain layer for initiatives.

pub mod activity;
pub mod assignees;
pub mod events;
pub mod history;
pub mod lookup;
pub mod models;
pub mod ports;
pub mod reads;
pub mod resources;
pub mod service;
