//! The pure core of every metered gateway: a paid upstream call admitted
//! check by check, forwarded, metered while its answer streams, and settled
//! exactly once. No I/O, clock or randomness: the gateway's shell gathers
//! facts, keeps time and carries out the effects.
//!
//! Design: the metered-gateway pattern (MACRO-7312). This crate has no callers
//! yet; gateways move onto it one per change, each proven byte-equal against
//! the code it replaces.

#![deny(missing_docs)]

pub mod admission;
pub mod call;
pub mod meter;
