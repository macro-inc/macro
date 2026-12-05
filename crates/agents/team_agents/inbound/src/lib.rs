#![deny(missing_docs)]
//! Part of `team_agents`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! HTTP routes.

pub mod axum_router;
pub mod browser_network_router;
pub mod browser_proxies_router;
pub mod oversight_router;
pub mod own_costs_router;
pub mod owner_time_zone_router;
pub mod people_router;
