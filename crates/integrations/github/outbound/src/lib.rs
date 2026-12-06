#![deny(missing_docs)]
//! Part of `github`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters for the github domain.

#[cfg(any(feature = "link", feature = "sync"))]
pub(crate) mod github_http;
#[cfg(any(feature = "link", feature = "sync"))]
pub(crate) mod graphql;

#[cfg(feature = "sync")]
pub mod code_review_stack;
#[cfg(feature = "link")]
pub mod github_auth_client;
#[cfg(feature = "link")]
pub mod github_oauth_client;
#[cfg(feature = "sync")]
pub mod github_sync_client;
#[cfg(feature = "link")]
pub mod pg_github_repo;
#[cfg(feature = "sync")]
pub mod pg_github_sync_repo;
#[cfg(feature = "installation_claims")]
pub mod pg_installation_claims;
#[cfg(feature = "sync")]
pub mod pull_request_diff;
#[cfg(any(feature = "link", feature = "sync"))]
pub(crate) mod pull_request_metadata;

#[cfg(feature = "sync")]
pub mod connection_gateway_realtime;
