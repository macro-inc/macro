#![deny(missing_docs)]
//! Part of `teams`: the outbound adapters behind the core's ports: storage, queues and external clients.

#[cfg(feature = "ai_billing")]
pub mod billing_seats;
pub mod colleague_directory;
pub mod contacts_enqueuer;
pub mod crm_enqueuer;
pub mod customer_repo;
pub mod join_announcement_repo;
pub mod team_analytics;
pub mod team_crm_settings_repo;
pub mod team_repo;

#[path = "../../src/sdk_domain.rs"]
pub(crate) mod sdk_domain;
