#![deny(missing_docs)]
//! Entity access control for cloud storage.
//!
//! This crate provides a hexagonal architecture implementation for checking
//! user access levels to various entities (documents, chats, projects, etc.).
//!
//! # Architecture
//!
//! - **domain**: Contains domain models, ports (traits), and the service implementation
//! - **outbound**: the PostgreSQL adapters, in the `entity_access_outbound`
//!   crate
//! - **inbound**: Contains adapters for incoming requests (Axum extractors)
//!
//! # Usage
//!
//! ```ignore
//! use entity_access::{
//!     domain::{ports::EntityAccessService, service::EntityAccessServiceImpl},
//! };
//! use entity_access_outbound::PgAccessRepository;
//!
//! let pool: sqlx::PgPool = /* ... */;
//! let repo = PgAccessRepository::new(pool);
//! let service = EntityAccessServiceImpl::new(repo);
//!
//! // Check access
//! let access = service.get_access_level("user-id", "doc-id", EntityType::Document).await?;
//! ```
//!
//! Domain layer for entity access.
//!
//! Contains models, ports (traits), and the service implementation.

pub mod models;

pub mod ports;

/// Which found items a batch preview may describe to its caller.
pub mod preview;

pub mod service;

pub mod telemetry;

#[cfg(feature = "explain_binary")]
pub mod explain;

/// Receipt construction from authenticated facts and resolved permissions.
pub mod receipts;
