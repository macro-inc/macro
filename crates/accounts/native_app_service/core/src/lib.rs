#![deny(missing_docs)]
//! The domain behind dynamically updating the Tauri application: bundle
//! models, the ports it reads bundles through, and the update service.

/// the model structs and fn impls
pub mod models;
/// ports for communication with the outside world
pub mod ports;
/// implementation of the service via composing ports
pub mod service;
