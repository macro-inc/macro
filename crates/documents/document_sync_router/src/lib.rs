#![deny(missing_docs)]
//! The sync-router: forwards sync-protocol frames between the host's local sockets and a per-document downstream.
//!
//! Chapter 1: the downstream is the existing Cloudflare Durable Object
//! sync-service, dialed per `(connection, document)` so the DO sees each user
//! as an ordinary peer. The router parses only the multiplex envelope
//! (`sync_service_bebop_schema`'s `ToRouter`/`FromRouter`); inner sync
//! payloads pass through untouched.
//!
//! Chapter 2 swaps the [`domain::ports::DownstreamFactory`] implementation for
//! one that consistent-hashes document ids across native sync services. The
//! router core does not change.

/// The domain: models, ports and services. No I/O (`document_sync_router_core`).
pub use document_sync_router_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`document_sync_router_outbound`).
pub use document_sync_router_outbound as outbound;

/// Socket lifecycle and upstream adapter composition.
pub use document_sync_router_inbound::session;
