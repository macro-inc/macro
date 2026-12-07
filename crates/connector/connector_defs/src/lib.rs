#![deny(missing_docs)]
//! The connector service's provider definitions: one file per provider in
//! `definitions/`, embedded in the binary at build time, plus the map from
//! Macro Connect's apps to them ([`connect_apps`]) for the grant migration.

use connector_core::model::ProviderId;
use connector_core::provider_def::ProviderDef;
use serde::Deserialize;

/// Every definition file, `(file stem, text)`, sorted by file name.
const FILES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/definitions.rs"));

/// The Macro Connect app map, as its file says.
const CONNECT_APPS: &str = include_str!("../connect_apps.yaml");

/// Every embedded definition file as `(file stem, text)`, sorted by file
/// name. A definition's ID is its file stem.
pub fn files() -> &'static [(&'static str, &'static str)] {
    FILES
}

/// Every provider definition, parsed with the format's
/// `deny_unknown_fields`. `Err` names every file that doesn't parse or
/// isn't named by its ID.
pub fn definitions() -> Result<Vec<ProviderDef>, DefsError> {
    let mut defs = Vec::with_capacity(FILES.len());
    let mut problems = Vec::new();
    for (stem, text) in FILES {
        match serde_yaml::from_str::<ProviderDef>(text) {
            Ok(def) if def.id.0 == *stem => defs.push(def),
            Ok(def) => problems.push(format!(
                "definitions/{stem}.yaml: id `{}` is not the file name",
                def.id.0
            )),
            Err(e) => problems.push(format!("definitions/{stem}.yaml: {e}")),
        }
    }
    if problems.is_empty() {
        Ok(defs)
    } else {
        Err(DefsError(problems))
    }
}

/// Definitions or the app map that don't load: one line per problem.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", .0.join("\n"))]
pub struct DefsError(pub Vec<String>);

/// How Macro Connect got the OAuth client a row's grant was issued to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectClient {
    /// Connect's own pre-registered client (`client_registration = "own_app"`).
    Own,
    /// The deployment's Client ID Metadata Document.
    Cimd,
    /// A client registered at the authorization server (DCR).
    Dcr,
}

/// How Connect authenticated its own client at a token endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectClientAuth {
    /// HTTP Basic (`ClientAuth::Basic`).
    Basic,
    /// `client_id` and `client_secret` in the body (`ClientAuth::Post`).
    Post,
}

/// Connect's per-customer client for an app where one consent can end the
/// same vendor user's older grants (`consent_revokes`). New consents use the
/// shared client; a migrated grant keeps the one it was issued to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Partition {
    /// The grant's `client_id` is
    /// `https://<host>/v1/oauth/clients/{partition}/client-metadata.json`.
    CimdDocument,
    /// The grant's DCR client holds
    /// `https://<host>/v1/oauth/callback/{partition}` as its redirect URI.
    DcrCallback,
}

/// One Macro Connect row kind and the provider its grants move to.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectApp {
    /// Connect's `app_id` on the row: a registry app ID, or `<app>:api` for
    /// the hidden second grant of an app's REST flow.
    pub app_id: String,
    /// Matches only rows with this tenant (Datadog's site). `None` matches a
    /// row without one, or any tenant when no entry names it.
    #[serde(default)]
    pub tenant: Option<String>,
    /// The provider the row's grant becomes a connection of.
    pub provider: ProviderId,
    /// How Connect got the grant's client.
    pub client: ConnectClient,
    /// How Connect authenticated its own client at the token endpoint, for
    /// the provider's secrets; own clients only.
    #[serde(default)]
    pub client_auth: Option<ConnectClientAuth>,
    /// The connection config key the row's tenant fills (Zendesk's
    /// `subdomain`).
    #[serde(default)]
    pub tenant_config: Option<String>,
    /// The provider an API key stored beside the row's grant becomes a
    /// connection of (Granola's).
    #[serde(default)]
    pub api_key_provider: Option<ProviderId>,
    /// Connect's per-customer client, if the app had one.
    #[serde(default)]
    pub partition: Option<Partition>,
    /// Connect's MCP server URL for the row, when the provider reaches it as
    /// an allowed host or MCP endpoint (informational).
    #[serde(default)]
    pub mcp_url: Option<String>,
}

/// Every Macro Connect row kind and its provider, from `connect_apps.yaml`.
pub fn connect_apps() -> Result<Vec<ConnectApp>, DefsError> {
    serde_yaml::from_str(CONNECT_APPS)
        .map_err(|e| DefsError(vec![format!("connect_apps.yaml: {e}")]))
}

/// The entry for a Connect row with `app_id` and `tenant`: the one naming
/// that tenant, else the app's entry without a tenant.
pub fn connect_app<'a>(
    apps: &'a [ConnectApp],
    app_id: &str,
    tenant: Option<&str>,
) -> Option<&'a ConnectApp> {
    let of_app = || apps.iter().filter(|a| a.app_id == app_id);
    of_app()
        .find(|a| a.tenant.is_some() && a.tenant.as_deref() == tenant)
        .or_else(|| of_app().find(|a| a.tenant.is_none()))
}

#[cfg(test)]
mod test;
