#![deny(missing_docs)]
//! The `computer_screen` family: re-exports its layers as `domain` and
//! `outbound`. Depend on a layer crate directly when you need only one:
//! - `computer_screen_core`: the domain: models, ports and services. No I/O.
//! - `computer_screen_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`computer_screen_core`).
pub use computer_screen_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`computer_screen_outbound`).
pub use computer_screen_outbound as outbound;
