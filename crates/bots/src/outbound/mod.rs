//! Outbound adapters for bots.

#[cfg(feature = "properties")]
/// Which agents may go in a task's or project's Agent field.
pub mod agent_eligibility;
#[cfg(feature = "realtime")]
/// Connection-gateway publisher for changed bot profiles.
pub mod connection_gateway_profiles;
/// Postgres bot repository.
pub mod pg_bots_repo;
