#![deny(missing_docs)]
//! Concrete implementations of `frecency_core`'s ports: Postgres storage
//! (feature `postgres`) and the system clock.

#[cfg(feature = "postgres")]
pub mod postgres;

pub mod time;
