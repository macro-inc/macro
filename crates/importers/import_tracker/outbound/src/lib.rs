#![deny(missing_docs)]
//! Part of `import_tracker`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// Paced, retried reads through a user's connected app.
pub mod connection;
