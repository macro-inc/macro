#![deny(missing_docs)]
//! Web search and page fetch for agents and the SDK, behind a vendor port.
//!
//! The domain admits each request against the caller's AI allowance and meters
//! the vendor's credits to them; [`outbound::tavily`] is the vendor adapter.
//!
//! Web search use cases, independent of HTTP and vendors.

pub mod models;
pub mod ports;
pub mod service;
