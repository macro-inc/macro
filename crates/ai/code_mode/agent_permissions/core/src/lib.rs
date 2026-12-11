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

/// The PostHog flag that turns agent permissions on for a person: the
/// harness gates their agents' programs, and the `/agent-permissions` API
/// answers them. Off, everything behaves as before agent permissions.
pub const AGENT_PERMISSIONS_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_AGENT_PERMISSIONS;

pub mod handle;
pub mod memory_catalog;
pub mod model;
pub mod ports;
pub mod resolve;
pub mod service;
