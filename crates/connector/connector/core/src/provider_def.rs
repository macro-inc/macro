//! A provider as data: the file format for the definitions. One file per app;
//! unknown fields are refused, so a typo can't silently change behaviour.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::model::{ProviderId, Scope};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderDef {
    pub id: ProviderId,
    pub name: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub scope_descriptions: BTreeMap<String, String>,
    pub connect: ConnectDef,
    pub api: ApiDef,
    pub identify: IdentifyDef,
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
    Form { fields: Vec<FieldDef>, credential: FormCredential },
    /// A fixed MCP server in the catalog (a vendor's own MCP endpoint).
    McpOauth { server_url: String },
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
    /// Allowed hosts, first is the default for path-only requests. `{name}`
    /// fills one whole DNS label from config.
    pub hosts: Vec<String>,
    #[serde(default)]
    pub base_path: String,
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
}
