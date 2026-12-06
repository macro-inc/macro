#![deny(missing_docs)]
//! Macro Connect's customer accounts: customers, their keys and usage, signup
//! and email verification, and the metering every customer-key request runs
//! through.

pub mod domain;
#[cfg(feature = "inbound")]
pub mod inbound;
#[cfg(test)]
mod test_logs;
#[cfg(test)]
mod test_snapshot;
#[cfg(feature = "test-support")]
pub mod test_support;
