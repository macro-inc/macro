//! Read-only intent classification and field extraction for the Command K composer.
#![deny(missing_docs)]

pub mod domain;
pub mod inbound;
pub mod outbound;
mod telemetry;
#[cfg(test)]
mod test_spans;
