#![deny(missing_docs)]
//! Personal and team booking links, availability, and booking lifecycle.
//!
//! Scheduling policy and capability contracts.

pub mod availability;
pub mod models;
pub mod ports;
pub mod service;

mod recovery;

pub mod booking_link_models;
pub mod booking_links;

pub mod insights;
pub mod management;

pub mod administration;

/// In-memory doubles of the scheduling ports, for this family's tests.
#[cfg(any(test, feature = "test-utils"))]
#[doc(hidden)]
#[allow(missing_docs)]
pub mod testing;
