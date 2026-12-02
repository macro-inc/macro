#![deny(missing_docs)]
//! Facade over the split `computer_screen` crates, kept so imports such as
//! `computer_screen::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `computer_screen_core`: the domain: models, ports and services. No I/O.
//! - `computer_screen_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`computer_screen_core`).
pub use computer_screen_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`computer_screen_outbound`).
pub use computer_screen_outbound as outbound;
