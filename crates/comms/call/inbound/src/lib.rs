#![deny(missing_docs)]
//! Part of `call`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

/// Axum handler and router for calls.
pub mod axum_router;

/// Background reconciliation of active calls against their RTC rooms.
pub mod stale_call_sweeper;

/// AI toolset exposing call records to agents.
#[cfg(feature = "ai_tools")]
pub mod toolset;
