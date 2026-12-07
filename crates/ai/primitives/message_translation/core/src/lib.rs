#![deny(missing_docs)]
//! Display-only message translation: authorized loading, cache, preparation
//! (placeholders, indexed HTML, parts), validation and parse-based rebuild,
//! behind the translator, source, region and cache ports. No I/O.
mod html;
mod markdown;
mod service;
mod text;
mod translator;
pub use service::*;
pub use translator::*;
#[cfg(test)]
mod test;
