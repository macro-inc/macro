#![deny(missing_docs)]
//! Part of `static_file`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters.

mod sfs_client;

pub use sfs_client::CdnStaticFileRepo;
