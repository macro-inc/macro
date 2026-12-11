#![deny(missing_docs)]
//! Nango Cloud as a source of connections: a user connects an app through
//! Nango's own pre-approved OAuth app (Nango-managed credentials), and Nango
//! keeps the grant.
//!
//! - Connecting: a connect session (`POST /connect/sessions`) tagged with
//!   the user and the app opens Nango's Connect UI
//!   ([`ConnectStep::NangoConnect`](integrations_core::models::ConnectStep));
//!   completing lists the user's connections by those tags and keeps the
//!   newest. Nothing the browser reports is trusted.
//! - A connection is a row in `nango_connections` naming the Nango
//!   integration and connection id.
//! - API calls go through Nango's proxy, only under the app's configured API
//!   base; MCP through a Nango agent session pinned to the connection,
//!   cached per process until shortly before it expires.
//! - Nango serves what the catalog's `nango` rows say (its source's status
//!   included); its own list, the environment's integrations read from
//!   Nango ([`apps`]), only checks that a row's integration is there.
//! - Rows keep the app id a connect was made for (`app_slug`, the
//!   connection's handle) and the integration key (`integration_key`, the
//!   catalog's `source_app`).

pub(crate) mod api;
pub(crate) mod apps;
pub(crate) mod models;
pub(crate) mod repo;
pub(crate) mod source;

pub use api::{NangoClient, NangoConfig};
pub use apps::NangoAppCatalog;
pub use repo::NangoRepo;
pub use source::{ID, INFO, NangoSource, NangoVendor};
