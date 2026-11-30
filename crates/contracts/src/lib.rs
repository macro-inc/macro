//! Contracts: signing packets, their public signing links, and the audit
//! trail behind a Certificate of Completion.
//!
//! A packet is one aggregate (`domain::models::Packet`). Every change is a
//! pure transition in `domain::lifecycle`, applied by `domain::service` to the
//! stored packet under a row lock. Mail leaves through an outbox the same
//! transaction writes, so a packet and the messages it owes commit together.
#![deny(missing_docs)]

pub mod domain;
pub mod inbound;
pub mod outbound;
pub mod wiring;
