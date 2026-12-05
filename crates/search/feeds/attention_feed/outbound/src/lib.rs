#![deny(missing_docs)]
//! Part of `attention_feed`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Adapters implementing the shared feed ports.

pub mod mail;
pub mod notifications;
pub mod signals;
pub mod soup;
pub mod triggers;
