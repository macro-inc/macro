//! Pure, zero-I/O core domain, harness adapters, ACP session multiplexer, and
//! transcript framing for `macrod`.
//!
//! Nothing in this crate performs filesystem, network, process, or async
//! runtime I/O. Every invariant (path-traversal-proof session IDs, Unix socket
//! path length bounds, dialog state matching, and ACP routing) is enforced at
//! the type boundary and unit-tested deterministically.

pub mod adapter;
pub mod adopted;
pub mod guard;
pub mod mcp;
pub mod model;
pub mod mux;
pub mod permission;
pub mod policy;
pub mod ports;
pub mod service_unit;
pub mod setup_mcp;
pub mod transcript;

/// Alias for [`model`] so callers can reference domain types via `macrod_core::domain`.
pub use model as domain;
