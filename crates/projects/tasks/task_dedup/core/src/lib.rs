#![deny(missing_docs)]
//! Task duplicate detection.
//!
//! The crate keeps the duplicate-detection workflow behind ports so the judge,
//! match persistence, and live-update transport can be swapped independently.
//! Embedding, reranking, and vector storage are provided by the [`embedding`]
//! crate's traits and injected as generic parameters into [`service::TaskDedupService`].
//!
//! Domain model, ports, and service for task duplicate detection.

/// The labeled corpus schema the semantic evaluation of duplicate detection
/// runs against.
pub mod eval;
pub mod models;
pub mod ports;
pub mod service;
