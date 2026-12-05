//! Agent permissions: for each person, which hand-written SDK methods their
//! agents' code may call without asking (allow), only after they say yes
//! (ask), or never (deny).
//!
//! A policy is an id and sparse entries, each covering a kind (`send`), an
//! entity and kind (`crm:read`) or one method (`Task.rename`). Each person
//! points each agent at one of their policies, several agents may share one,
//! and a session holds its own method entries from "allow in this session"
//! answers. Resolution, most specific first: the session's method entry, the
//! policy's method, entity × kind and kind entries, then a constant allow. A
//! method the SDK catalog doesn't know is denied. People set anything; agents
//! only tighten.

#![deny(missing_docs)]

pub mod domain;
#[cfg(feature = "inbound")]
pub mod inbound;
pub mod outbound;
