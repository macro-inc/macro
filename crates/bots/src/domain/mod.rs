//! Domain layer for bots.

#[cfg(feature = "ports")]
/// The agents a person may assign to a task or project.
pub mod assignee_agents;
/// Bot lifecycle event contracts.
pub mod events;
/// Bot domain models.
pub mod models;
#[cfg(feature = "ports")]
/// Bot ports.
pub mod ports;
#[cfg(feature = "ports")]
/// Pushes changed bot profiles to the people who see them.
pub mod profile_fanout;
#[cfg(feature = "ports")]
/// Bot service.
pub mod service;
/// Token utilities.
pub mod tokens;
