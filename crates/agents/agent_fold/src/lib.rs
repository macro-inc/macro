#![deny(missing_docs)]
//! The `agent_fold` family: re-exports its layers as `domain` and `inbound`.
//! Depend on a layer crate directly when you need only one:
//! - `agent_fold_core`: the domain: models, ports and services. No I/O.
//! - `agent_fold_inbound`: wire envelopes and wasm-bindgen glue around the core.

/// Domain models, the fold, and the query port.
pub use agent_fold_core as domain;

/// Adapters that drive the fold from outside - today, the browser's.
pub use agent_fold_inbound as inbound;

/// In-memory port implementations and recorded fixtures, for tests.
#[cfg(any(test, feature = "test-utils"))]
pub use agent_fold_core::testing;
