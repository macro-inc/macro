#![deny(missing_docs)]
//! The notifications inbox: the viewer's pending notifications grouped by
//! the entity they are filed under and cut into rows, one per conversation
//! thread, channel top level, email thread, task, pull request, request or
//! agent session, served as one paginated, live-updating list. Each row also
//! says who it is from and what the viewer can do from it, as data.
//!
//! # Architecture
//!
//! - **domain**: rows, membership policy, and the page, recompute, done,
//!   clear, seen and undo use cases.
//! - **outbound**: clear updates to the viewer's sessions over the
//!   connection gateway.
//!
//! Paging, notification loading, acknowledgment and the adapters over the
//! services that own the data are the shared feed layer's
//! (`crates/search/feeds/attention_feed`).
//!
//! Notification inbox domain: models, policy, rows and the service.

pub mod models;
pub mod policy;
pub mod ports;
pub mod rows;
pub mod service;
