//! The contact graph: who each user knows, built from message and call
//! activity and explicit relationships. Models, ports and the domain service.
//!
//! HTTP and the SQS worker are `contacts_inbound`; the Postgres, SQS and
//! connection gateway adapters are `contacts_outbound`.

#![deny(missing_docs)]

/// The list backfill and the legacy-graph audit.
pub mod backfill;
/// The per-viewer rollout of the list-aware directory reads.
pub mod list_reads;
/// The rollout gate for list-aware directory messages.
pub mod list_writes;
/// Domain models for contact graphs and users.
pub mod models;
/// Port traits defining boundaries between domain and infrastructure.
pub mod ports;
/// Domain service implementing business logic.
pub mod service;
