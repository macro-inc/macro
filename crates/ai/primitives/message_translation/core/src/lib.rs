#![deny(missing_docs)]
//! Display-only message translation: source authorization, validation, cache
//! identity, batching and the provider and cache ports. No I/O.
mod service;
pub mod source_text;
mod validation;
pub use service::*;
