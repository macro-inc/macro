#![deny(missing_docs)]
//! Part of `image_generation`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Provider and static file storage adapters.

pub mod gemini;
pub mod lexical;
pub mod references;
pub mod static_files;
