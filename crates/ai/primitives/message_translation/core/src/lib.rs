#![deny(missing_docs)]
//! Display-only message translation: authorized loading, cache, parts and
//! retries behind the source, masking, translator and cache ports. Masking and
//! the reply checks live in the lexical service. No I/O.
mod service;
mod translator;
pub use service::*;
pub use translator::*;
#[cfg(test)]
mod test;
