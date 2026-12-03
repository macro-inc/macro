#![deny(missing_docs)]
//! Home widgets: the items a person shows live on their own Home, a document
//! of any kind (an artifact among them) or a database, in their order and
//! with how each shows.
//!
//! - **domain**: the widget, the use cases and their ports.
//! - **inbound**: the `/home-widgets` routes (feature `inbound`).
//! - **outbound**: widgets in Postgres and access through entity access
//!   (feature `outbound`).

pub mod domain;

#[cfg(feature = "inbound")]
pub mod inbound;

#[cfg(feature = "outbound")]
pub mod outbound;
