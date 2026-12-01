#![deny(missing_docs)]
//! Part of `database_sql_runner`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! HTTP adapters for SQL over the authenticated viewer's databases.

#[cfg(feature = "inbound")]
pub mod axum_router;

#[cfg(feature = "ai_tools")]
pub mod toolset;
