#![deny(missing_docs)]
//! System properties crate.
//!
//! Provides types and database operations for system-managed properties.
//! System properties are predefined by the system and cannot be created or deleted by users,
//! but users can apply them to entities and manage their values.
//!
//! # Architecture
//!
//! This crate follows hexagonal architecture:
//! - `model` - Domain models (entities, value objects, errors)
//! - `port` - Port definitions (traits/interfaces)
//! - `service` - Service trait and implementation
//! - `system_properties_outbound` provides the separate PostgreSQL adapter.
//!
//! # Example
//!
//! ```ignore
//! use system_properties::{
//!     domain::{
//!         model::{EmailAttachmentInput, EmailAttachmentProperty},
//!         service::{SystemPropertiesService, SystemPropertiesServiceImpl},
//!     },
//!     outbound::pgpool::PgSystemPropertiesRepository,
//! };
//!
//! let repository = PgSystemPropertiesRepository::new(pool);
//! let service = SystemPropertiesServiceImpl::new(repository);
//!
//! service.set_email_attachment_properties(vec![
//!     EmailAttachmentInput {
//!         entity_id: "doc_123".to_string(),
//!         entity_type: EntityType::Document,
//!         properties: EmailAttachmentProperty {
//!             subject: Some("Hello".to_string()),
//!             ..Default::default()
//!         },
//!     },
//! ]).await?;
//! ```
//!
//! Domain layer for system properties.
//!
//! Contains models, port definitions (traits), and service logic.

pub mod legacy_status_write;
pub mod model;
pub mod port;
pub mod service;

/// Name of the team definition customized teams' companies hold their own
/// Stage on. Nothing writes it since CRM settings keep the team's default
/// stages; the property loaders still read it.
pub const CRM_TEAM_STAGE_DEFINITION_NAME: &str = "Deal Stage";
