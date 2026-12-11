#![deny(missing_docs)]
//! Part of `integrations`: the outbound plumbing the sources share: the
//! `mcp_servers` table and its OAuth sign-ins, the address-guarded HTTP
//! client, the audit sink, vendors' OAuth redirects and the app metadata
//! Macro ships. Each source lives in its own crate under
//! `crates/integrations/sources`; `integration_catalog` composes them.
//!
//! For the source crates and `integration_catalog` only. Everything else
//! depends on `integrations_core` (its services, ports and types, and
//! `integrations_core::mcp_runtime` for the services as composed); a
//! composition root gets the rest from `integration_catalog`. The modules
//! are hidden from docs, nothing re-exports them, and `cargo x deps` (layer
//! `integration_plumbing`) and ast-grep
//! (`rust-integrations-plumbing-in-catalog-only`,
//! `rust-integrations-plumbing-not-reexported`) refuse any other user.

/// The display metadata Macro ships for apps.
#[doc(hidden)]
pub mod app_metadata;
/// The audit sinks: one structured event per call.
#[doc(hidden)]
pub mod audit;
/// Address-guarded HTTP clients for user-chosen servers.
#[doc(hidden)]
pub mod guarded_http;
/// What the hosted sources share when reading their apps: the cache window
/// and the one-source-per-app rule.
#[doc(hidden)]
pub mod hosted_apps;
/// The monogram icon a source gives an app with no vendor icon.
#[doc(hidden)]
pub mod icons;
/// The `mcp_servers` rows, and Macro's OAuth client for them.
#[doc(hidden)]
pub mod mcp_servers;
/// Macro's built-in directory of vendor MCP servers (`mcp_overlays`), which
/// splits the `mcp_servers` rows between the native and custom sources.
#[doc(hidden)]
pub mod overlays;
/// Vendors' OAuth redirects, resolved under an address policy.
#[doc(hidden)]
pub mod redirects;

use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;

#[doc(hidden)]
/// A source's id for an app, as [`ServedBy`](integrations_core::served::ServedBy)
/// records it. Sources' ids are never empty; one that is (a bad row) is
/// recorded as `unknown` rather than failing the call.
pub fn served_app(id: &str) -> integrations_core::serving::SourceAppId {
    integrations_core::serving::SourceAppId::parse(id.trim())
        .unwrap_or_else(|_| integrations_core::serving::SourceAppId::unknown())
}

#[doc(hidden)]
/// A user id read back from a connection table.
pub fn parse_user(user: &str) -> Result<MacroUserIdStr<'static>, Report> {
    MacroUserIdStr::parse_from_str(user)
        .map(CowLike::into_owned)
        .map_err(|error| rootcause::report!("stored user id is malformed: {error}"))
}
