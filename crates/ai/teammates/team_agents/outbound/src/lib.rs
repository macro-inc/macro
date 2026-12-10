#![deny(missing_docs)]
//! Part of `team_agents`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Adapters for the team agent ports.

pub mod agent_addresses;
pub mod agent_api_keys;
pub mod agent_git_repos;
pub mod billing_model_costs;
pub mod calendar_time_zones;
#[cfg(feature = "email-rpc")]
pub mod email_service_mail;
pub mod hosted_runtimes_computers;
pub mod http_proxy_prober;
pub mod kms_proxy_credentials;
pub mod pg_activity;
pub mod pg_browser_proxies;
pub mod pg_team_agents_repo;
pub mod setup_notices;
pub mod team_membership;
