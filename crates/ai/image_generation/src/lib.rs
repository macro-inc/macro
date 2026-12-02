#![deny(missing_docs)]
//! Facade over the split `image_generation` crates, kept so imports such as
//! `image_generation::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `image_generation_core`: the domain: models, ports and services. No I/O.
//! - `image_generation_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `image_generation_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`image_generation_core`).
pub use image_generation_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`image_generation_inbound`).
pub use image_generation_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`image_generation_outbound`).
pub use image_generation_outbound as outbound;
