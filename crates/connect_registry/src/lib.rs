#![deny(missing_docs)]

//! Macro Connect's embedded, validated app catalog.

use std::{
    collections::{BTreeMap, HashSet},
    fmt,
    str::FromStr,
    sync::LazyLock,
};

use chrono::NaiveDate;
use serde::Deserialize;
use url::Url;

mod embedded;

#[cfg(test)]
mod test;

/// A stable catalog app identifier.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Deserialize)]
#[serde(try_from = "String")]
pub struct AppId(String);

impl AppId {
    /// Parse a lowercase ASCII identifier, with internal digits, hyphens, or underscores.
    pub fn parse(value: &str) -> Result<Self, AppIdError> {
        let valid = value
            .bytes()
            .next()
            .is_some_and(|first| first.is_ascii_lowercase())
            && value.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
            });
        if valid {
            Ok(Self(value.to_owned()))
        } else {
            Err(AppIdError {
                value: value.to_owned(),
            })
        }
    }

    /// Return the stable identifier as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for AppId {
    type Error = AppIdError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl FromStr for AppId {
    type Err = AppIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl fmt::Display for AppId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The supplied app identifier has an invalid shape.
#[derive(Debug, thiserror::Error)]
#[error("invalid app id: {value}")]
pub struct AppIdError {
    value: String,
}

/// A way to use a vendor connection.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    /// Connect over MCP, through the gateway.
    Mcp,
    /// Connect through the vendor's API.
    Api,
}

/// Who serves an app's MCP.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Connector {
    /// The vendor's own MCP server; Connect forwards to it.
    #[default]
    VendorMcp,
    /// Connect's own MCP server over the vendor's regular API, labelled as such.
    Api,
}

/// How Connect obtains an OAuth client for the vendor.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ClientRegistration {
    /// Client ID metadata document.
    Cimd,
    /// Dynamic client registration.
    Dcr,
    /// A pre-registered Connect OAuth app.
    OwnApp,
    /// An API key when the vendor offers no OAuth.
    ApiKey,
    /// The connecting customer's own app, set up at connect time. Stored on
    /// grants, not in `app.toml`: see [`App::customer_app`].
    CustomerApp,
}

/// How a token request authenticates and encodes itself at a vendor API's
/// token endpoint.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ApiTokenRequest {
    /// Form body with the client secret in it (Linear).
    FormPost,
    /// JSON body with the client secret in it (Atlassian).
    JsonPost,
    /// JSON body with HTTP Basic client authentication (Notion).
    JsonBasic,
}

/// How a vendor API's token endpoint answers a code.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ApiTokenResponse {
    /// The grant is the body itself: `access_token` and friends at the top.
    #[default]
    Standard,
    /// Slack's `oauth.v2.access` for an install with a bot: the user's grant
    /// is under `authed_user`, and the top level is the workspace's bot token,
    /// with `team.id` and `bot_user_id` beside it.
    /// <https://docs.slack.dev/authentication/installing-with-oauth>
    SlackV2,
}

/// The vendor's regular OAuth app flow, for calling its API directly. Tokens
/// from an MCP server's own authorization server don't work on the REST API.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApiOAuth {
    /// Vendor authorize endpoint for Connect's OAuth app.
    pub authorization_url: String,
    /// Vendor token endpoint for Connect's OAuth app.
    pub token_url: String,
    /// Scopes for the API.
    #[serde(default)]
    pub scopes: Vec<String>,
    /// Scopes older grants hold that cover some of `scopes`: each older scope
    /// names the newer ones it covers. A change to `scopes` binds new
    /// consents only; a grant holding the older scope still does the job
    /// (Slack's `search:read`, before `search:read.public` and its siblings).
    #[serde(default)]
    pub legacy_scopes: BTreeMap<String, Vec<String>>,
    /// Joins `scopes` in the authorize URL. Linear wants a comma.
    #[serde(default = "default_scope_separator")]
    pub scope_separator: String,
    /// The authorize URL's parameter for `scopes`. Slack asks for a user's
    /// scopes as `user_scope`, keeping `scope` for its bot's.
    #[serde(default = "default_scope_param")]
    pub scope_param: String,
    /// Extra query parameters for the authorize URL.
    #[serde(default)]
    pub authorize_params: BTreeMap<String, String>,
    /// How the token endpoint takes its requests.
    pub token_request: ApiTokenRequest,
    /// How the token endpoint answers a code.
    #[serde(default)]
    pub token_response: ApiTokenResponse,
    /// The vendor's MCP server accepts this token too, so one consent covers
    /// both. Otherwise the connect flow runs the MCP consent, then this one.
    #[serde(default)]
    pub serves_mcp: bool,
    /// Where disconnect revokes this flow's grant, when it isn't the app's
    /// `revocation_url`: the API's own OAuth server.
    #[serde(default)]
    pub revocation_url: Option<String>,
    /// How this flow's `revocation_url` is called.
    #[serde(default)]
    pub revocation: Revocation,
    /// What a call to this flow's own `revocation_url` kills; required with it.
    #[serde(default)]
    pub revokes: Option<Revokes>,
}

impl ApiOAuth {
    /// Whether a grant holding `granted` covers `scope`: it holds `scope`, or
    /// an older scope that covers it (`legacy_scopes`).
    pub fn covers(&self, granted: &[String], scope: &str) -> bool {
        granted.iter().any(|held| {
            held == scope
                || self
                    .legacy_scopes
                    .get(held)
                    .is_some_and(|covered| covered.iter().any(|newer| newer == scope))
        })
    }

    /// Each older scope covers at least one scope the flow asks for now, only
    /// those, and isn't asked for itself.
    fn legacy_scopes_are_valid(&self) -> bool {
        self.legacy_scopes.iter().all(|(older, covered)| {
            !self.scopes.contains(older)
                && !covered.is_empty()
                && covered.iter().all(|newer| self.scopes.contains(newer))
        })
    }
}

/// The vendor's API takes only a key the user creates at the vendor, never an
/// OAuth token (guarantee 2: API keys only where the vendor has no OAuth for
/// it). The connect flow asks for the key before the MCP consent, checks it
/// against `check_url`, and keeps it beside the MCP grant; the token export
/// returns it. Granola's REST API is the case: its own OAuth tokens are
/// refused there (`connect/docs/research/README.md`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApiKeyAuth {
    /// What the key is called, e.g. "Granola API key".
    pub label: String,
    /// Where the user creates one, in a sentence, including any plan it needs.
    pub help: String,
    /// The vendor's page or doc for creating a key, HTTPS.
    pub settings_url: String,
    /// A read-only GET Connect sends with `Authorization: Bearer <key>` to
    /// check a pasted key: a 2xx accepts it, a 401 or 403 refuses it. HTTPS.
    pub check_url: String,
    /// Every key starts with this, e.g. `grn_`; a pasted value that doesn't
    /// is refused before any request.
    #[serde(default)]
    pub prefix: Option<String>,
}

impl ApiKeyAuth {
    fn is_valid(&self) -> bool {
        let https = |url: &str| Url::parse(url).is_ok_and(|url| url.scheme() == "https");
        !self.label.trim().is_empty()
            && !self.help.trim().is_empty()
            && https(&self.settings_url)
            && https(&self.check_url)
            && self
                .prefix
                .as_deref()
                .is_none_or(|prefix| !prefix.is_empty())
    }
}

impl App {
    /// An `[api_key]` section, where there is one, fits the app: valid
    /// itself, `access = ["mcp", "api"]`, the vendor's own MCP, and no
    /// `[api]` flow.
    fn api_key_is_valid(&self) -> bool {
        self.api_key.as_ref().is_none_or(|key| {
            key.is_valid()
                && self.api.is_none()
                && self.connector == Connector::VendorMcp
                && self.access == [Access::Mcp, Access::Api]
        })
    }
}

fn default_scope_separator() -> String {
    " ".to_owned()
}

fn default_scope_param() -> String {
    "scope".to_owned()
}

/// What an admin of the user's organization has to do at the vendor for this
/// app, because Connect can't do it for them.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrgSetup {
    /// One sentence on what the admin does and what happens without it.
    pub summary: String,
    /// The steps, in order. Written for the admin, without the callback URL.
    pub steps: Vec<String>,
    /// Where the admin does it: the vendor's settings page, or its instructions
    /// when the page's address depends on the organization.
    pub settings_url: String,
    /// Connecting fails until this is done. Otherwise the connection works, with
    /// less access.
    #[serde(default)]
    pub required: bool,
    /// The admin adds a URL of Connect's, which differs per deployment.
    #[serde(default)]
    pub allowlist: Option<OrgAllowlist>,
}

/// Which of Connect's URLs a vendor's allowlist takes.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum OrgAllowlist {
    /// The exact OAuth callback (Datadog).
    Callback,
    /// A pattern covering Connect's whole host (Atlassian).
    Host,
}

impl OrgSetup {
    fn is_valid(&self) -> bool {
        !self.summary.trim().is_empty()
            && !self.steps.is_empty()
            && self.steps.iter().all(|step| !step.trim().is_empty())
            && Url::parse(&self.settings_url).is_ok_and(|url| url.scheme() == "https")
    }
}

/// The part of an app's address that differs per vendor account, such as
/// Zendesk's subdomain. The user enters it on the connect page, and it fills
/// `{tenant}` in the app's `mcp_url`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tenant {
    /// What the field is called on the connect page.
    pub label: String,
    /// One sentence on where the user finds it.
    pub help: String,
    /// The account brings its own OAuth client and MCP connection, which its
    /// admin makes at the vendor: Zendesk's "Bring your own provider". The
    /// admin's steps are the app's `org_setup`.
    #[serde(default)]
    pub byo: Option<Byo>,
    /// The only values it takes, picked from a list instead of typed:
    /// Datadog's sites. Empty means any one DNS label.
    #[serde(default)]
    pub choices: Vec<TenantChoice>,
    /// The tenant of a connection made before the app asked for one, which
    /// has none stored: Datadog's US1, which the app meant until it asked.
    #[serde(default)]
    pub legacy: Option<String>,
}

/// One value a `[tenant]` with choices takes.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TenantChoice {
    /// What fills `{tenant}`, exactly.
    pub value: String,
    /// What the connect page shows for it.
    pub label: String,
    /// Where its admin does the app's `org_setup`, when that differs per
    /// choice; absent keeps the `org_setup`'s own.
    #[serde(default)]
    pub settings_url: Option<String>,
}

impl Tenant {
    /// Choices that each make an HTTPS `mcp_url` and an HTTPS settings URL,
    /// with no value twice, no own client (an admin's pasted URL can't be
    /// checked against a list), and a `legacy` that is one of them.
    pub fn choices_are_valid(&self, mcp_url: &str) -> bool {
        let mut values = HashSet::new();
        let each_valid = self.choices.iter().all(|choice| {
            let https = |url: &str| Url::parse(url).is_ok_and(|url| url.scheme() == "https");
            !choice.label.trim().is_empty()
                && !choice.value.is_empty()
                && choice.value.trim() == choice.value
                && values.insert(choice.value.as_str())
                && Url::parse(&mcp_url.replace(TENANT_PLACEHOLDER, &choice.value))
                    .is_ok_and(|url| url.scheme() == "https" && url.host_str().is_some())
                && choice.settings_url.as_deref().is_none_or(https)
        });
        let legacy_valid = self
            .legacy
            .as_deref()
            .is_none_or(|legacy| values.contains(legacy));
        if self.choices.is_empty() {
            return self.legacy.is_none();
        }
        each_valid && legacy_valid && self.byo.is_none()
    }
}

/// Whether an account's own OAuth client and connection is the only way in.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Byo {
    /// The vendor refuses Connect's own client, so the connect page asks for
    /// the account's until it has one.
    Required,
    /// Connect's own client works; an account may still use its own.
    Optional,
}

/// The placeholder in a tenant app's `mcp_url`.
pub const TENANT_PLACEHOLDER: &str = "{tenant}";

/// The placeholder in a `github` style `revocation_url` for the OAuth client's id.
pub const CLIENT_ID_PLACEHOLDER: &str = "{client_id}";

/// How a vendor's revocation endpoint is called.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Revocation {
    /// A form POST of `token`, with no client authentication; any 2xx
    /// succeeds. Google's.
    #[default]
    Token,
    /// Slack's `auth.revoke`: a form POST of `token`, succeeding only on a 2xx
    /// whose JSON body has `ok: true`.
    Slack,
    /// RFC 7009: a form POST of `token` and `token_type_hint`, with the OAuth
    /// client's authentication: HTTP Basic when it has a secret, else
    /// `client_id` in the form.
    Rfc7009,
    /// Meta's Graph API: a DELETE of `/me/permissions` with the access token
    /// as a bearer token.
    Meta,
    /// A POST with the access token as a bearer token and no body: Dropbox's
    /// `/2/auth/token/revoke`, Linear's `/oauth/revoke`.
    Bearer,
    /// A JSON POST of `{"token": ...}` with the OAuth client's HTTP Basic
    /// authentication: Notion's API.
    JsonBasic,
    /// GitHub's "Delete an app authorization": a DELETE with the OAuth
    /// client's HTTP Basic authentication and the access token in a JSON
    /// body, at a URL holding `{client_id}`.
    Github,
}

/// What one call to a vendor's revocation endpoint kills. Recorded per entry
/// from the vendor's own docs (or its server's code), beside the entry.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Revokes {
    /// Only the token sent and what came from the same consent: another
    /// consent by the same vendor user keeps its own tokens.
    Token,
    /// The vendor user's whole grant to Connect's app: every token any
    /// consent of that user holds dies, whichever customer or Connect user
    /// it was for (Google: every client of the project; Slack: one shared
    /// token). Disconnect leaves it while another live connection may be the
    /// same vendor user.
    Grant,
}

/// What a vendor's authorization server does to a user's older grants when
/// the same user consents again. Recorded per app from the vendor's server
/// code or a live test, beside the field.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ConsentRevokes {
    /// Shown by the vendor's server code or a live test: a new consent
    /// revokes every older grant the same vendor user gave the same OAuth
    /// client (for a CIMD client, the same client and redirect URI), as
    /// Cloudflare's workers-oauth-provider does with its default
    /// `revokeExistingGrants`. Connect gives each customer its own client,
    /// so only two Connect users of one customer can collide, and the older
    /// connection goes to needs_reauth.
    ClientGrants,
    /// The server carries workers-oauth-provider's fingerprint but nothing
    /// shows whether it keeps the library's default. Connect still gives each
    /// customer its own client, which costs nothing, but marks no connection.
    UnverifiedClientGrants,
}

/// Whether an app can be shown in the catalog.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The app is available to connect.
    Live,
    /// The app is awaiting approval or conformance.
    Pending,
}

/// A vendor app in the Macro Connect catalog.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct App {
    /// Stable id, matching the app's directory name.
    pub id: AppId,
    /// Display name.
    pub name: String,
    /// One-line account capabilities, based on the vendor's tools.
    pub description: String,
    /// Supported ways to use this connection.
    pub access: Vec<Access>,
    /// Who serves this app's MCP. Defaults to the vendor.
    #[serde(default)]
    pub connector: Connector,
    /// Vendor-owned remote MCP URL. Empty for an API connector, which has none.
    #[serde(default)]
    pub mcp_url: String,
    /// How Connect obtains an OAuth client.
    pub client_registration: ClientRegistration,
    /// Explicit OAuth scopes, if required by the vendor.
    pub scopes: Vec<String>,
    /// Connect takes the user's own app instead of Connect's: the vendor
    /// refuses Connect's app outside its home workspace.
    #[serde(default)]
    pub customer_app: bool,
    /// Extra query parameters for the vendor authorize URL, such as Google's
    /// `access_type = "offline"`.
    #[serde(default)]
    pub authorize_params: BTreeMap<String, String>,
    /// The vendor's token revocation endpoint, called when a user
    /// disconnects; absent means disconnecting leaves the grant at the vendor.
    /// GitHub's holds `{client_id}`, which the grant's OAuth client fills.
    #[serde(default)]
    pub revocation_url: Option<String>,
    /// How `revocation_url` is called.
    #[serde(default)]
    pub revocation: Revocation,
    /// What one call to `revocation_url` kills; required with it.
    #[serde(default)]
    pub revokes: Option<Revokes>,
    /// What a new consent by the same vendor user does to their older
    /// grants; absent means it leaves them.
    #[serde(default)]
    pub consent_revokes: Option<ConsentRevokes>,
    /// How long, in seconds, a refresh token from the MCP server's OAuth
    /// lasts when its token answer doesn't say (`refresh_token_expires_in`)
    /// and each refresh issues a new one, with the evidence in a comment.
    /// Connect then refreshes the grant before it ends even if nobody uses
    /// it. Absent: unknown, and an unused grant lives as long as the vendor
    /// lets it.
    #[serde(default)]
    pub refresh_token_expires_in: Option<u32>,
    /// OAuth for the vendor's API; present when `access` includes `api`.
    #[serde(default)]
    pub api: Option<ApiOAuth>,
    /// The vendor's API takes a user's key instead of OAuth; present when
    /// `access` includes `api` and there is no `api` flow.
    #[serde(default)]
    pub api_key: Option<ApiKeyAuth>,
    /// Setup an organization's admin must do at the vendor.
    #[serde(default)]
    pub org_setup: Option<OrgSetup>,
    /// Each connection names its vendor account's address; `mcp_url` holds
    /// `{tenant}` where it goes.
    #[serde(default)]
    pub tenant: Option<Tenant>,
    /// The app that replaced this one: its connections keep working, but
    /// catalog listings leave it out. `datadog_us5`, now a site of `datadog`.
    #[serde(default)]
    pub superseded_by: Option<AppId>,
    /// Pipedream app slugs replaced by this app.
    pub pipedream_app_slugs: Vec<String>,
    /// Catalog availability.
    pub status: Status,
    /// Date of the last OAuth metadata probe.
    #[serde(deserialize_with = "deserialize_date")]
    pub probed: NaiveDate,
    /// The vendor's embedded SVG icon, when available.
    #[serde(skip)]
    pub icon_svg: Option<&'static str>,
}

impl App {
    /// An HTTPS `revocation_url` that fits its `revocation` style; only the
    /// default style may go without one.
    fn revocation_is_valid(&self) -> bool {
        Self::revocation_valid(self.revocation_url.as_deref(), self.revocation)
            && self.revocation_url.is_some() == self.revokes.is_some()
            && self.api.as_ref().is_none_or(|api| {
                Self::revocation_valid(api.revocation_url.as_deref(), api.revocation)
                    && api.revocation_url.is_some() == api.revokes.is_some()
            })
    }

    /// Whether each customer gets its own OAuth client at this vendor, so
    /// one customer's consent can't end another's grant.
    pub fn client_per_customer(&self) -> bool {
        self.consent_revokes.is_some()
    }

    /// Whether a new consent is known to end the same vendor user's older
    /// grants to the same client.
    pub fn consent_ends_older_grants(&self) -> bool {
        self.consent_revokes == Some(ConsentRevokes::ClientGrants)
    }

    /// What revoking a grant kills, for the grant `revocation_for` names.
    pub fn revokes_for(&self, api_grant: bool) -> Option<Revokes> {
        match &self.api {
            Some(api) if api_grant && api.revocation_url.is_some() => api.revokes,
            _ => self.revokes,
        }
    }

    /// Where and how disconnect revokes a grant: an `[api]` flow's grant at
    /// the API's own endpoint when it names one, else the app's.
    pub fn revocation_for(&self, api_grant: bool) -> Option<(Revocation, &str)> {
        match &self.api {
            Some(api) if api_grant && api.revocation_url.is_some() => {
                Some((api.revocation, api.revocation_url.as_deref()?))
            }
            _ => Some((self.revocation, self.revocation_url.as_deref()?)),
        }
    }

    fn revocation_valid(revocation_url: Option<&str>, revocation: Revocation) -> bool {
        match revocation_url {
            Some(url) => {
                Url::parse(url).is_ok_and(|url| url.scheme() == "https")
                    && (revocation == Revocation::Github) == url.contains(CLIENT_ID_PLACEHOLDER)
            }
            None => revocation == Revocation::Token,
        }
    }

    /// The MCP URL for one connection: `tenant` fills `{tenant}`.
    pub fn mcp_url_for(&self, tenant: Option<&str>) -> String {
        match tenant {
            Some(tenant) => self.mcp_url.replace(TENANT_PLACEHOLDER, tenant),
            None => self.mcp_url.clone(),
        }
    }

    /// The tenant a user entered, as it goes into `mcp_url`: one of the
    /// tenant's choices when it has them, else one lowercase DNS label. Takes
    /// the whole address too (`https://acme.zendesk.com/agent`). None for
    /// anything else, or for an app without a tenant.
    pub fn normalize_tenant(&self, input: &str) -> Option<String> {
        let tenant = self.tenant.as_ref()?;
        if !tenant.choices.is_empty() {
            let input = input.trim().to_ascii_lowercase();
            return tenant
                .choices
                .iter()
                .find(|choice| choice.value == input)
                .map(|choice| choice.value.clone());
        }
        let suffix = self
            .mcp_url
            .split_once(TENANT_PLACEHOLDER)
            .map(|(_, rest)| rest.split('/').next().unwrap_or_default())
            .unwrap_or_default();
        let input = input.trim().to_ascii_lowercase();
        let input = input
            .strip_prefix("https://")
            .or_else(|| input.strip_prefix("http://"))
            .unwrap_or(&input);
        let host = input.split('/').next().unwrap_or_default();
        let label = if suffix.is_empty() {
            host
        } else {
            host.strip_suffix(suffix).unwrap_or(host)
        };
        let bytes = label.as_bytes();
        let valid = (1..=63).contains(&bytes.len())
            && bytes
                .iter()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
            && bytes.first() != Some(&b'-')
            && bytes.last() != Some(&b'-');
        valid.then(|| label.to_owned())
    }

    /// The tenant of a connection with none stored: the app's `legacy`, for
    /// grants made before it asked. None means the connection has to choose.
    pub fn legacy_tenant(&self) -> Option<&str> {
        self.tenant.as_ref()?.legacy.as_deref()
    }

    /// The org setup for one connection's tenant: a choice's own settings URL
    /// replaces the app's.
    pub fn org_setup_for(&self, tenant: Option<&str>) -> Option<OrgSetup> {
        let mut setup = self.org_setup.clone()?;
        let settings_url = self
            .tenant
            .as_ref()
            .zip(tenant)
            .and_then(|(config, tenant)| {
                config.choices.iter().find(|choice| choice.value == tenant)
            })
            .and_then(|choice| choice.settings_url.clone());
        if let Some(settings_url) = settings_url {
            setup.settings_url = settings_url;
        }
        Some(setup)
    }

    /// The connection URL an admin pasted, for an app whose accounts bring
    /// their own: the tenant's MCP URL plus one id segment, exactly. The
    /// gateway sends the user's token there, so nothing else passes. None for
    /// anything else, or for an app without `byo`.
    pub fn byo_url(&self, tenant: &str, input: &str) -> Option<String> {
        self.tenant.as_ref()?.byo?;
        let base = self.mcp_url_for(Some(tenant));
        let input = input.trim();
        let id = input.strip_prefix(&base)?.strip_prefix('/')?;
        let id = id.strip_suffix('/').unwrap_or(id);
        let valid =
            (1..=64).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_alphanumeric());
        valid.then(|| format!("{base}/{id}"))
    }
}

/// A malformed or inconsistent embedded catalog.
#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    /// An app TOML file could not be parsed.
    #[error("invalid app.toml for {directory}: {source}")]
    Parse {
        /// The containing app directory.
        directory: &'static str,
        /// TOML parse error.
        #[source]
        source: toml::de::Error,
    },
    /// An id differs from its directory name.
    #[error("app id {id} differs from directory {directory}")]
    IdMismatch {
        /// Parsed app id.
        id: AppId,
        /// Containing app directory.
        directory: &'static str,
    },
    /// Two app entries use one id.
    #[error("duplicate app id: {0}")]
    DuplicateId(AppId),
    /// A Pipedream slug maps to multiple apps.
    #[error("duplicate Pipedream app slug: {0}")]
    DuplicatePipedreamSlug(String),
    /// An MCP URL is not HTTPS.
    #[error("invalid MCP URL for {0}")]
    InvalidMcpUrl(AppId),
    /// The access list is not one of the catalog's supported combinations.
    #[error("invalid access for {0}")]
    InvalidAccess(AppId),
    /// An API connector needs `access = ["mcp", "api"]`, no MCP URL, and an
    /// `[api]` flow whose one consent covers it.
    #[error("invalid API connector: {0}")]
    InvalidConnector(AppId),
    /// An `[api_key]` app needs `access = ["mcp", "api"]`, the vendor's own
    /// MCP, no `[api]` flow, a label and help, and HTTPS URLs.
    #[error("invalid api_key for {0}")]
    InvalidApiKey(AppId),
    /// Org setup with no summary, no steps, or a settings URL that isn't HTTPS.
    #[error("invalid org_setup for {0}")]
    InvalidOrgSetup(AppId),
    /// `{tenant}` in an `mcp_url` without a `[tenant]` section, or the reverse,
    /// or a blank label or help.
    #[error("invalid tenant for {0}")]
    InvalidTenant(AppId),
    /// `superseded_by` names no live app whose tenant choices reach this
    /// app's server.
    #[error("invalid superseded_by for {0}")]
    InvalidSuccessor(AppId),
    /// A revocation URL is not HTTPS, a `revocation` style other than `token`
    /// has no URL, or a `github` style URL lacks `{client_id}`.
    #[error("invalid revocation URL for {0}")]
    InvalidRevocationUrl(AppId),
    /// An `[api]` `legacy_scopes` entry covers nothing, covers a scope the
    /// flow doesn't ask for, or is asked for itself.
    #[error("invalid legacy_scopes for {0}")]
    InvalidLegacyScopes(AppId),
    /// `refresh_token_expires_in` is under a minute, or set on an app with no
    /// MCP server's OAuth to apply it to.
    #[error("invalid refresh_token_expires_in for {0}")]
    InvalidRefreshTokenLifetime(AppId),
    /// A live app has no icon and is absent from the known exception list.
    #[error("live app has no icon: {0}")]
    MissingIcon(AppId),
}

struct EmbeddedApp {
    directory: &'static str,
    toml: &'static str,
    icon_svg: Option<&'static str>,
}

// Apps without a qualifying official SVG mark.
const NO_OFFICIAL_SVG_ICON: &[&str] = &["apollo", "dialpad", "klaviyo", "monday", "pipedrive"];

static APPS: LazyLock<Result<Vec<App>, RegistryError>> = LazyLock::new(load_apps);

fn deserialize_date<'de, D>(deserializer: D) -> Result<NaiveDate, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = toml::value::Datetime::deserialize(deserializer)?;
    NaiveDate::parse_from_str(&value.to_string(), "%Y-%m-%d").map_err(serde::de::Error::custom)
}

/// Return every embedded app, after parsing and validating the full catalog.
///
/// An error indicates a broken build artifact and should fail service startup.
pub fn all_apps() -> Result<&'static [App], &'static RegistryError> {
    APPS.as_ref().map(Vec::as_slice)
}

fn load_apps() -> Result<Vec<App>, RegistryError> {
    let mut apps = Vec::with_capacity(embedded::EMBEDDED.len());
    let mut ids = HashSet::new();
    let mut slugs = HashSet::new();

    for embedded in embedded::EMBEDDED {
        let mut app: App =
            toml::from_str(embedded.toml).map_err(|source| RegistryError::Parse {
                directory: embedded.directory,
                source,
            })?;
        app.icon_svg = embedded.icon_svg;

        if app.id.as_str() != embedded.directory {
            return Err(RegistryError::IdMismatch {
                id: app.id,
                directory: embedded.directory,
            });
        }
        if !ids.insert(app.id.clone()) {
            return Err(RegistryError::DuplicateId(app.id));
        }
        for slug in &app.pipedream_app_slugs {
            if !slugs.insert(slug.clone()) {
                return Err(RegistryError::DuplicatePipedreamSlug(slug.clone()));
            }
        }
        match app.connector {
            Connector::VendorMcp => {
                if !Url::parse(&app.mcp_url_for(Some("tenant")))
                    .is_ok_and(|url| url.scheme() == "https")
                {
                    return Err(RegistryError::InvalidMcpUrl(app.id));
                }
            }
            Connector::Api => {
                if !app.mcp_url.is_empty()
                    || app.access != [Access::Mcp, Access::Api]
                    || !app.api.as_ref().is_some_and(|api| api.serves_mcp)
                {
                    return Err(RegistryError::InvalidConnector(app.id));
                }
            }
        }
        if !matches!(
            app.access.as_slice(),
            [Access::Mcp] | [Access::Mcp, Access::Api]
        ) {
            return Err(RegistryError::InvalidAccess(app.id));
        }
        if !app.api_key_is_valid() {
            return Err(RegistryError::InvalidApiKey(app.id));
        }
        if app
            .org_setup
            .as_ref()
            .is_some_and(|setup| !setup.is_valid())
        {
            return Err(RegistryError::InvalidOrgSetup(app.id));
        }
        let templated = app.mcp_url.contains(TENANT_PLACEHOLDER);
        let tenant_valid = app.tenant.as_ref().is_some_and(|tenant| {
            !tenant.label.trim().is_empty()
                && !tenant.help.trim().is_empty()
                && tenant.choices_are_valid(&app.mcp_url)
        });
        // An account's own connection needs the admin's steps to show.
        let byo_valid = app
            .tenant
            .as_ref()
            .is_none_or(|tenant| tenant.byo.is_none() || app.org_setup.is_some());
        if templated != app.tenant.is_some() || (templated && !tenant_valid) || !byo_valid {
            return Err(RegistryError::InvalidTenant(app.id));
        }
        if !app.revocation_is_valid() {
            return Err(RegistryError::InvalidRevocationUrl(app.id));
        }
        if !app
            .api
            .as_ref()
            .is_none_or(ApiOAuth::legacy_scopes_are_valid)
        {
            return Err(RegistryError::InvalidLegacyScopes(app.id));
        }
        if app
            .refresh_token_expires_in
            .is_some_and(|seconds| seconds < 60 || app.mcp_url.is_empty())
        {
            return Err(RegistryError::InvalidRefreshTokenLifetime(app.id));
        }
        if app.status == Status::Live
            && app.icon_svg.is_none()
            && !NO_OFFICIAL_SVG_ICON.contains(&app.id.as_str())
        {
            return Err(RegistryError::MissingIcon(app.id));
        }
        apps.push(app);
    }
    for app in &apps {
        let Some(successor) = &app.superseded_by else {
            continue;
        };
        if !superseded_by_is_valid(app, apps.iter().find(|other| &other.id == successor)) {
            return Err(RegistryError::InvalidSuccessor(app.id.clone()));
        }
    }

    Ok(apps)
}

/// A superseded app's successor is live, superseded by nothing itself, and
/// reaches the same server through one of its tenant's choices, so whoever
/// used the old entry can choose it there.
fn superseded_by_is_valid(app: &App, successor: Option<&App>) -> bool {
    successor.is_some_and(|successor| {
        successor.status == Status::Live
            && successor.superseded_by.is_none()
            && successor.tenant.as_ref().is_some_and(|tenant| {
                tenant
                    .choices
                    .iter()
                    .any(|choice| successor.mcp_url_for(Some(&choice.value)) == app.mcp_url)
            })
    })
}
