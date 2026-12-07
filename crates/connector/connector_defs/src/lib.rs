//! The connector service's provider definitions: one file per app in
//! `definitions/`, embedded in the binary, plus the URL fixtures that pin what
//! vendors hold.
//!
//! Scaffold: `definitions()` returns nothing until the definitions land.

use connector_core::provider_def::ProviderDef;

/// Every provider definition, embedded at build time and parsed with the
/// format's `deny_unknown_fields`. `Err` names the first file that doesn't parse.
pub fn definitions() -> Result<Vec<ProviderDef>, String> {
    Ok(Vec::new())
}
