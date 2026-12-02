#![deny(missing_docs)]
//! Part of `calendar_events`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound calendar adapters.

/// Axum routes for authenticated calendar queries.
#[cfg(feature = "inbound")]
pub mod axum_router;

/// Queue worker driving calendar reminder dispatch.
#[cfg(feature = "dispatch")]
pub mod dispatch_worker;

/// Axum routes for asking to join calendar events shared with a channel.
#[cfg(feature = "inbound")]
pub mod join_request_router;

/// Axum routes for authenticated calendar event mutations.
#[cfg(feature = "inbound")]
pub mod mutation_router;
/// Read-only team sharing and personal availability settings.
#[cfg(feature = "inbound")]
pub mod team_router;
/// A person's own default time zone and device-zone prompt switch.
#[cfg(feature = "inbound")]
pub mod time_zone_router;

/// AI toolset adapter exposing calendar CRUD to agents.
#[cfg(feature = "ai_tools")]
pub mod toolset;

/// AI adapter for coverage-aware team calendar availability.
#[cfg(feature = "ai_tools")]
pub mod team_toolset;

#[cfg(feature = "inbound")]
/// Confirmed replacement HTTP operations.
pub mod replacement_router;
