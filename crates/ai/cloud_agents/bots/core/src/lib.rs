#![deny(missing_docs)]
//! Bot management hex crate.
//!
//! Domain layer for bots.

/// The agents a person may assign to a task or project.
pub mod assignee_agents;
/// Bot lifecycle event contracts.
pub mod events;
/// Bot domain models.
pub mod models;
/// Bot ports.
pub mod ports;
/// Pushes changed bot profiles to the people who see them.
pub mod profile_fanout;
/// Bot service.
pub mod service;
/// Token utilities.
#[cfg(any(test, feature = "test-utils"))]
#[doc(hidden)]
pub mod testing;
pub mod tokens;
