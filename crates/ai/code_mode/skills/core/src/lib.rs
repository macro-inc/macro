#![deny(missing_docs)]
//! Skills hexagonal architecture crate.
//!
//! Skills are markdown documents (document sub type `skill`) containing
//! instructions that AI reads and follows when the skill is referenced in an
//! AI input. This crate defines the skill discovery and reading toolset and other skill
//! functionality.
//!
//! # Architecture
//!
//! - **domain**: domain models, ports (traits), service implementation
//! - **inbound**: adapters for incoming requests (AI toolset, HTTP)
//! - **outbound**: adapters for external dependencies (search service)
//!
//! Domain layer for skills: models, ports, and the service implementation.

pub mod model;
pub mod ports;
pub mod selection;
pub mod service;
