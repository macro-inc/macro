#![deny(missing_docs)]
//! Sync multiplex envelopes, routing models, ports, and the router loop.
//! Inner document frames pass through unchanged; socket I/O lives in adapters.

pub mod envelope;
pub mod models;
pub mod ports;
pub mod router;
