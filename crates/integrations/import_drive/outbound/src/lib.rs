#![deny(missing_docs)]
//! Part of `import_drive`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! The fixed reads through a user's connected Google Drive.

/// The Drive v3 client over a connected app's API.
pub mod client;
