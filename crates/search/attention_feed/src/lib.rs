#![deny(missing_docs)]
//! Facade over the split `attention_feed` crates, kept so imports such as
//! `attention_feed::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `attention_feed_core`: the domain: models, ports and services. No I/O.
//! - `attention_feed_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `attention_feed_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`attention_feed_core`).
pub use attention_feed_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`attention_feed_inbound`).
#[cfg(feature = "inbound")]
pub use attention_feed_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`attention_feed_outbound`).
#[cfg(feature = "outbound")]
pub use attention_feed_outbound as outbound;

#[cfg(any(test, feature = "test-utils"))]
pub use attention_feed_core::test_support;
