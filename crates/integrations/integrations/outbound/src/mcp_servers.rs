//! The `mcp_servers` rows (the built-in vendor servers and the servers users
//! add by URL), signed in to with Macro's own OAuth client and dialed in
//! process. Both sources that read the table are built from these parts:
//! `source_native` (rows at a built-in address, and GitHub's toggle row) and
//! `source_custom` (every other row), split by [`crate::overlays`].

pub mod models;
pub mod oauth;
pub mod persisting_credential_store;
/// The `mcp_servers` table, credentials encrypted at rest.
pub mod pg_server_repo;
#[cfg(feature = "providers")]
pub mod provider_registry;
/// Pending OAuth sign-ins, kept in Redis.
pub mod redis_state_store;
pub mod server_access;
/// A source's view of the rows: listing, dialing, signing in, changing.
pub mod server_rows;
/// The ports the servers' parts are built against.
pub mod store;

/// An in-memory [`store::OAuthClient`], for tests.
#[cfg(any(test, feature = "test-fakes"))]
pub mod fake_oauth;
/// An in-memory [`store::McpServerStore`], for tests.
#[cfg(any(test, feature = "test-fakes"))]
pub mod memory_store;
