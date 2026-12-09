#![deny(missing_docs)]
//! Part of `stripe_inbox`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! The background loops that apply events and run the audit.

pub mod worker;
