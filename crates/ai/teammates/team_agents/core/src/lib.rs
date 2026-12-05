#![deny(missing_docs)]
//! Agent teammates: AI members of a team, each a real Macro account with its
//! own Macro computer and workspace repository.
//!
//! Inviting one creates its account (no sign-in), joins it to the team with
//! an included seat, creates its workspace repository, and buys its computer
//! through the normal per-computer purchase. The computer's enrollment
//! carries the agent's fresh credentials to the brain in its image.
//!
//! # Architecture
//!
//! - **domain**: models, ports, and the service.
//! - **inbound**: the Axum router (feature `inbound`).
//! - **outbound**: Postgres, teams, API key, repository and computer adapters
//!   (feature `outbound`).
//!
//! Models, ports and the service.

pub mod activity;
pub mod admission;
pub mod agent_admin;
pub mod browser_network;
pub mod browser_proxies;
pub mod models;
pub mod oversight;
pub mod own_costs;
pub mod owner_time_zone;
pub mod people;
pub mod ports;
pub mod proxy_admin;
pub mod service;
pub mod tasks_changed;
pub mod voice;
