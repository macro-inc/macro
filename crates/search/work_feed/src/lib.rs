#![deny(missing_docs)]
//! Facade over the split `work_feed` crates, kept so imports such as
//! `work_feed::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `work_feed_core`: the domain: models, ports and services. No I/O.

/// The domain: models, ports and services. No I/O (`work_feed_core`).
pub use work_feed_core as domain;
