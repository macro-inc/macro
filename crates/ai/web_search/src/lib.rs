#![deny(missing_docs)]
//! Facade over the split `web_search` crates, kept so imports such as
//! `web_search::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `web_search_core`: the domain: models, ports and services. No I/O.
//! - `web_search_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `web_search_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`web_search_core`).
pub use web_search_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`web_search_inbound`).
pub use web_search_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`web_search_outbound`).
pub use web_search_outbound as outbound;
