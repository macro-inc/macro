#![deny(missing_docs)]
//! Part of `passwords`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Secret and metadata persistence adapters.

pub mod availability;
pub mod openbao;
pub mod postgres;
pub mod vault_setup;

#[cfg(test)]
#[path = "../../tests/support/mod.rs"]
#[expect(
    dead_code,
    reason = "Shared domain fixtures expose modes used by other layer suites"
)]
mod test_support;
