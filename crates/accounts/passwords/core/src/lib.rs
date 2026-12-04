#![deny(missing_docs)]
//! Team credential vault: policy in domain, metadata in Postgres, values in OpenBao.
//!
//! Provider-independent vault model and authorization service.

pub mod agent;
pub mod models;
pub mod ports;
pub mod service;
pub mod trace_context;

#[cfg(test)]
extern crate self as passwords_core;

#[cfg(test)]
#[path = "../../tests/support/mod.rs"]
mod test_support;
