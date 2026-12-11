#![deny(missing_docs)]
//! Notification service library.
//!
//! This crate provides a hexagonal architecture-based notification system
//! for sending notifications via multiple channels (WebSocket, push, email).
//!
//! This crate is the domain. The HTTP routes, AI tool and queue workers are
//! `notification_inbound`; the database, queue, Redis, WebSocket gateway, SNS
//! and SES adapters are `notification_outbound`.

pub mod active_notification_ids;
pub mod agent_session_settings;
pub mod bulk_action;
pub mod channel_settings;
pub mod events;
pub mod item_preferences;
pub mod models;
pub mod opt_out;
pub mod ports;
pub mod retention;
pub mod section_settings;
pub mod service;

/// W3C trace context carried across the ingress queue.
#[doc(hidden)]
pub mod trace_context;
