//! Fonts for the document engines: reading font files in the containers they
//! arrive in. This crate is the start of the one font system the
//! presentation, Word and design engines share (font files, the font
//! database, embedded fonts); for now it holds the WOFF, WOFF2 and MicroType
//! Express decoders.

#![deny(missing_docs)]

pub mod mtx;
pub mod woff;
