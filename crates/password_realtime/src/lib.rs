//! Live fan-out of `macro.password_vault` hints to subscribers on this
//! process, keyed by vault. Hints carry ids only and grant nothing: the
//! GraphQL subscription re-reads each id as its subscriber through the
//! `passwords` service. No composition root; starts no tasks itself.
#![deny(missing_docs)]

pub mod domain;
#[cfg(feature = "kafka")]
pub mod outbound;
