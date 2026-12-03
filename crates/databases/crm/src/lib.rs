#![deny(missing_docs)]
//! The `crm` family: re-exports its layers as `domain`, `inbound` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `crm_core`: the domain: models, ports and services. No I/O.
//! - `crm_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `crm_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain module contains the domain logic for CRM
pub use crm_core as domain;

/// The inbound module contains the inbound adapters for CRM
#[cfg(any(
    feature = "inbound",
    feature = "ai_tools",
    feature = "call_link",
    all(test, feature = "axum")
))]
pub use crm_inbound as inbound;

/// The outbound module contains the outbound adapters for CRM
#[cfg(any(
    feature = "outbound",
    feature = "search",
    feature = "lookup",
    feature = "email_discovery",
    feature = "call_link",
    feature = "trash_purge"
))]
pub use crm_outbound as outbound;
