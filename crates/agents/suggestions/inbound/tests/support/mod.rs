//! The suggestion service over Postgres, with fakes for everything else: the
//! harness the service, resolution and adapter tests share.
#![allow(dead_code, unused_imports)]

pub mod harness;
pub mod runs;

pub use harness::*;
