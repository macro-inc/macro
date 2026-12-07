#![deny(missing_docs)]
//! Display-only message translation: source authorization, validation,
//! compaction, cache identity, batching and the translator and cache ports. No I/O.
mod compact;
mod service;
pub mod source_text;
mod translator;
mod validation;
pub use service::*;
pub use translator::*;
