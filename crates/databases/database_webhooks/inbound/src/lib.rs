#![deny(missing_docs)]
// The end-to-end test's future, over the real databases service, is deep.
#![cfg_attr(test, recursion_limit = "256")]
//! Part of `database_webhooks`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Driving adapters: the Axum webhooks router.

pub mod axum_router;
