//! A provider as data: the file format for the definitions, modelled on
//! Nango's providers.yaml. One file per app; unknown fields are refused, so a
//! typo can't silently change behaviour.
//!
//! As in Nango: one base URL per provider; an MCP server is its own provider;
//! `alias` reuses another provider's definition (its OAuth app) and overrides
//! only what it names, e.g. `google-calendar` and `google-calendar-mcp` on
//! Google's OAuth client.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::model::{ProviderId, Scope};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderDef {
    pub id: ProviderId,
    pub name: String,
    /// Inherit every section this file leaves out from that provider.
    #[serde(default)]
    pub alias: Option<ProviderId>,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub scope_descriptions: BTreeMap<String, String>,
    /// Required unless inherited through `alias`.
    #[serde(default)]
    pub connect: Option<ConnectDef>,
    #[serde(default)]
    pub api: Option<ApiDef>,
    #[serde(default)]
    pub identify: Option<IdentifyDef>,
    /// part name → hook name, e.g. `classify: slack_ok_false`.
    #[serde(default)]
    pub hooks: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConnectDef {
    Oauth2Code {
        authorize_url: String,
        token_url: String,
        #[serde(default)]
        scopes: Vec<Scope>,
        #[serde(default)]
        pkce: bool,
        #[serde(default)]
        params: BTreeMap<String, String>,
        #[serde(default)]
        ask_first: Vec<FieldDef>,
        /// JSON path to the token when it isn't `access_token` (Slack: `authed_user.access_token`).
        #[serde(default)]
        token_path: Option<String>,
        /// Config to save from the token response: key → JSON pointer
        /// (Salesforce `instance_url`, Slack team ID).
        #[serde(default)]
        token_config: BTreeMap<String, String>,
        #[serde(default)]
        revoke_url: Option<String>,
    },
    AppInstall {
        install_url: String,
        token_url: String,
        #[serde(default)]
        user_token_url: Option<String>,
        #[serde(default)]
        installations_url: Option<String>,
    },
    Form {
        fields: Vec<FieldDef>,
        credential: FormCredential,
    },
    /// MCP authorization (discovery, CIMD or dynamic registration) against the
    /// server at `api.base_url` + `api.mcp_endpoint`.
    McpOauth {
        /// Scopes asked for on authorize when the caller names none (Macro
        /// Connect sends per-app scopes to many MCP servers).
        #[serde(default)]
        scopes: Vec<Scope>,
        /// Fixed authorize parameters, e.g. `prompt: login`.
        #[serde(default)]
        params: BTreeMap<String, String>,
    },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldDef {
    pub name: String,
    pub label: String,
    #[serde(default)]
    pub secret: bool,
    #[serde(default)]
    pub config: bool,
    /// Strict pattern the value must match (placeholders always have one).
    #[serde(default)]
    pub pattern: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum FormCredential {
    Key,
    Basic,
    SigningSecret,
    ClientCredentials { token_url: String },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApiDef {
    /// Every request goes under this, e.g. `https://api.notion.com`,
    /// `https://{shop}.myshopify.com/admin/api/2025-10`. `{name}` fills one
    /// whole DNS label or path segment from the connection's config.
    pub base_url: String,
    /// Extra hosts a request may name as a base-URL override (Google's other
    /// API hosts). Empty means no override; an absolute URL on the base
    /// URL's own host is always taken as a path under the base.
    #[serde(default)]
    pub allowed_hosts: Vec<String>,
    /// For MCP providers: the MCP endpoint's path under `base_url`, e.g. `/mcp`.
    #[serde(default)]
    pub mcp_endpoint: Option<String>,
    pub auth: AuthDef,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AuthDef {
    Bearer,
    Header { name: String, template: String },
    Query { name: String },
    Basic,
    Sigv4 { service: String },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdentifyDef {
    pub request: String,
    pub account_id: String,
    pub label: String,
    #[serde(default)]
    pub config: BTreeMap<String, String>,
    /// For an MCP server: the tool that says who consented, called in the
    /// handshake's session. `account_id` and `label` then point into its
    /// result's data (`structuredContent`, else the first text content as
    /// JSON). Without it the account is the server itself, unless the
    /// authorization server's `id_token` or userinfo names the user.
    #[serde(default)]
    pub tool: Option<IdentifyToolDef>,
}

/// An MCP tool call that identifies the account.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdentifyToolDef {
    /// The tool's name, e.g. `get_me`.
    pub name: String,
    /// Its arguments; empty when omitted.
    #[serde(default)]
    pub arguments: serde_json::Map<String, serde_json::Value>,
}
