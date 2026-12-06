//! Macro Connect's customer accounts: customers, their keys and usage, signup
//! and email verification, and the metering every customer-key request runs
//! through.

pub mod domain;
#[cfg(feature = "inbound")]
pub mod inbound;
#[cfg(feature = "test-support")]
pub mod test_support;
