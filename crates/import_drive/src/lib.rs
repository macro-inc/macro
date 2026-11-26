//! Read-only Google Drive inventory and downloads for the reviewed importer
//! in `crates/import`.
#![deny(missing_docs)]

/// The Drive's typed items and the read port.
pub mod domain;
/// The fixed reads through a user's connected Google Drive.
pub mod outbound;
