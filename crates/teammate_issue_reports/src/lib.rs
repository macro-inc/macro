#![deny(missing_docs)]
//! Problems agent teammates report about Macro, for Macro's engineers.
//!
//! - A teammate's runtime files a report when it hits something it cannot
//!   fix itself: a Macro service error, empty or garbled data, a missing
//!   capability, a refusal, or (at a lower priority) a site outside Macro
//!   blocking it.
//! - Reports of one problem (teammate, category, capability) within a day
//!   share one thread; new threads are rate limited per teammate and overall.
//! - The "Teammate Reports" system bot posts them into the engineers'
//!   channel of the environment the harness runs in ([`target`]).
//!
//! # Architecture
//!
//! - **domain**: models, the message, ports and the service.
//! - **outbound**: Postgres (feature `outbound`).
//!
//! The route and the channel adapter live in `agent_harness_service`
//! (`teammates`).

pub mod domain;
pub mod target;

#[cfg(feature = "outbound")]
pub mod outbound;
