#![deny(missing_docs)]
//! Generations: runs of hidden agent sessions, at onboarding and nightly,
//! that write each person's suggestions and routine suggestions through those
//! crates' tools.
//!
//! Generations, and the service that schedules and runs them.

pub mod audience;
pub mod cadence;
pub mod generation;
pub mod model;
pub mod night;
pub mod nightly;
pub mod ports;
pub mod service;
pub mod session;
