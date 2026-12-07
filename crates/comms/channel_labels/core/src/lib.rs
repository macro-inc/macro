#![deny(missing_docs)]
//! Channel labels: shared or private named groups of chat channels shown in the
//! Chat sidebar, following the hexagonal architecture pattern.
//!
//! Team labels are shared among members; personal labels are private to the
//! authenticated account. Without explicit scope, team members use team labels.
//! Every member of a team sees team labels in the same order and may
//! create, rename, delete, or move channels between them. A member only sees
//! the channels inside a label that they participate in. Empty labels stay
//! visible. Personal labels accept joined team, public, and private channels,
//! but never direct messages.
//! Scope transfers keep the label and its eligible contents together; shared
//! sections transferred to personal scope leave the team sidebar.
//! Smart tags match current channel attributes automatically. Their memberships
//! may overlap other tags and manual labels, and only include visible channels.
//! The additive sections API replaces explicit picks when a name rule is applied.
//! Verified team members can also see unjoined channels of that team in sections;
//! personal sections and legacy labels remain participant-only.
//!
//! # Architecture
//!
//! - **domain**: models, ports, and the service implementation.
//! - **inbound**: driving adapters (Axum HTTP router).
//! - **outbound**: driven adapters (Postgres repository).
//!
//! Domain layer: models, ports, and the channel labels service.

pub mod models;
pub mod ports;
pub mod service;
