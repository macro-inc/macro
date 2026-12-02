#![deny(missing_docs)]
//! Private email snoozes with durable inbox restoration and notification delivery.
//!
//! Domain layer for reminders.

// Not every feature set uses `test_visible!`.
#[allow(unused_imports)]
#[macro_use]
extern crate test_visibility;

#[cfg(feature = "ports")]
pub mod email_collection;
pub mod models;
#[cfg(feature = "ports")]
pub mod ports;
#[cfg(feature = "ports")]
pub mod service;

#[cfg(feature = "ports")]
pub mod email_followup;
