#![deny(missing_docs)]
//! Part of `import_attio`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The Attio REST v2 client over a connected app's API.
pub mod client;

/// A labelled stand-in workspace of synthetic records (feature `standin`).
#[cfg(any(test, feature = "standin"))]
pub mod standin;
