#![deny(missing_docs)]
//! Team policy, models and ports without direct I/O.
//!
//! [`model`] holds team, membership and billing facts. [`team_repo`] and
//! [`customer_repo`] define storage and billing capabilities. The `ports`
//! feature enables the team services and domain notice orchestration.
//! Persistence, provider clients and HTTP composition live in the sibling
//! adapter packages.

pub mod contacts_enqueuer;
pub mod crm_enqueuer;
pub mod crm_member_access;
pub mod customer_repo;
#[cfg(feature = "ports")]
pub mod domain_notice;
pub mod events;
pub mod invite_rewards;
#[cfg(feature = "ports")]
pub mod join_announcement;
pub mod model;
pub mod open_seat_release;
pub mod owned_entity_cleanup;
pub mod subscription_items;
pub mod team_analytics;
pub mod team_channels;
pub mod team_crm_settings_repo;
pub mod team_repo;
#[cfg(feature = "ports")]
pub mod team_service;

#[cfg(test)]
extern crate self as teams_core;
#[cfg(test)]
pub(crate) mod sdk_domain;

#[cfg(all(test, feature = "ports"))]
#[path = "../../src/sdk_service.rs"]
pub(crate) mod sdk_service;
