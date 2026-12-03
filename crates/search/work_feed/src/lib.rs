#![deny(missing_docs)]
//! The `work_feed` family: re-exports its layer as `domain`. Depend on a layer
//! crate directly when you need only one:
//! - `work_feed_core`: the domain: models, ports and services. No I/O.

/// The domain: models, ports and services. No I/O (`work_feed_core`).
pub use work_feed_core as domain;
