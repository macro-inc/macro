//! A vendor profile: what one vendor's OAuth server and API do, from its docs
//! and recorded responses. The TOML in `crates/connect_vendor_mock/profiles/` is this type.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use axum::http::{HeaderName, HeaderValue};
use serde::Deserialize;

use crate::{
    manifest::CONTROL_PREFIX,
    observation::{ApiKeyObservation, Observation},
};

/// One vendor's behaviour. Field docs name where each value must come from.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// The registry app id this profile imitates (`crates/connect_registry/apps/<app>`).
    pub app: String,
    /// Where every value below came from: vendor doc URLs, and
    /// `crates/connect_vendor_mock/observations/<app>/<file>` for recorded responses.
    /// At least one of each kind when both exist.
    pub sources: Vec<String>,
    /// How the vendor publishes its OAuth metadata.
    pub discovery: Discovery,
    /// How a client gets registered with the vendor.
    pub registration: Registration,
    /// What the token endpoint issues and how it fails.
    pub token: Token,
    /// What the user can grant at consent.
    pub scopes: Scopes,
    /// How the vendor's MCP endpoint or API limits and refuses requests.
    pub api: Api,
    /// The vendor's REST API takes only keys its users create, never an
    /// OAuth token: the registry's `[api_key]`.
    #[serde(default)]
    pub api_key: Option<ApiKey>,
}

/// How the vendor publishes its OAuth metadata (RFC 9728, RFC 8414).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Discovery {
    /// Recorded metadata: `crates/connect_vendor_mock/observations/<app>/metadata.json`.
    /// The mock serves its `protected_resource` and `authorization_server`
    /// documents with the vendor's URLs rewritten to the mock's origin.
    pub observed: String,
    /// What an unauthenticated MCP `initialize` gets: 401 with a challenge,
    /// or 200 with the challenge only on `tools/call` (Google).
    pub challenge_on: ChallengeOn,
    /// The API connector's (Drive) has no MCP discovery: Connect is given
    /// the endpoints in the registry instead.
    #[serde(default)]
    pub api_only: bool,
    /// The MCP address has an account subdomain. The mock represents that
    /// host with `/mock-tenant` before the recorded MCP path.
    #[serde(default)]
    pub tenant_addressed: bool,
    /// An External AI connection's alphanumeric path segment, recorded by
    /// the account probe. Its MCP URL is the account's MCP URL plus this id.
    pub connection_id: Option<String>,
}

/// The first MCP request that an unauthenticated client gets a challenge on.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChallengeOn {
    /// `initialize` answers 401 with the challenge.
    Initialize,
    /// Everything but a tokenless `tools/call` answers; that one gets the
    /// profile's `api.expired_token` response.
    ToolsCall,
}

/// How a client gets registered with the vendor, and how it authenticates.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Registration {
    /// Matches the registry's `client_registration`.
    pub kind: RegistrationKind,
    /// Client authentication the token endpoint accepts, as published in
    /// `token_endpoint_auth_methods_supported` (or the docs when unpublished).
    pub token_endpoint_auth_methods: Vec<String>,
    /// Methods accepted for an admin-made confidential client even when
    /// published metadata lists only `none` (Zendesk's observed behavior).
    #[serde(default)]
    pub confidential_client_auth_methods: Vec<String>,
    /// The token endpoint takes a public client (`none`) even when published
    /// metadata lists only secret methods (Float's observed behavior with
    /// Connect's CIMD client).
    #[serde(default)]
    pub accepts_unlisted_public_client: bool,
    /// The authorize page refuses an otherwise valid CIMD URL unless the
    /// client is already registered with the account.
    #[serde(default)]
    pub reject_unlisted_cimd: bool,
    /// DCR: fields the registration endpoint rejects a request without.
    #[serde(default)]
    pub dcr_required_fields: Vec<String>,
    /// DCR: whether a registered client can be forgotten by the vendor
    /// (Connect re-registers on `invalid_client`).
    #[serde(default)]
    pub dcr_clients_expire: bool,
    /// DCR: the `grant_types` the registration response gives back, when the
    /// vendor rewrites what was asked (Superhuman answers
    /// `["authorization_code"]` and still issues refresh tokens); `None`
    /// echoes the request.
    #[serde(default)]
    pub registered_grant_types: Option<Vec<String>>,
}

/// The registry's `client_registration`, as the vendor supports it.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RegistrationKind {
    /// Dynamic client registration (RFC 7591).
    Dcr,
    /// A client ID metadata document: the client id is a URL.
    Cimd,
    /// An OAuth app made at the vendor ahead of time, with a fixed client id.
    OwnApp,
}

/// What the vendor's token endpoint issues, and how it fails.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Token {
    /// Body format of a token response.
    pub response_format: ResponseFormat,
    /// `expires_in` the vendor sends; `None` when tokens don't expire and
    /// the vendor omits it.
    pub access_token_lifetime_seconds: Option<u64>,
    /// Whether refresh tokens are issued, and whether they rotate.
    pub refresh: Refresh,
    /// Rotating refresh: how long the previous refresh token still works.
    #[serde(default)]
    pub rotation_grace_seconds: u64,
    /// Refresh tokens die after this long (Google Testing mode: 7 days).
    pub refresh_token_lifetime_seconds: Option<u64>,
    /// A refresh token is issued only when this scope was granted
    /// (`offline_access` at Netlify); `None` issues one whenever `refresh`
    /// isn't `none`.
    #[serde(default)]
    pub refresh_requires_scope: Option<String>,
    /// The `errors` entry the vendor answered a refresh with when both the
    /// client and the token were unknown, when it judged the token first
    /// (`token_error.json`); `None` answers `invalid_client`.
    #[serde(default)]
    pub unknown_client_refresh: Option<String>,
    /// Whether a token response carries `scope`, and how it is separated.
    pub scope_in_response: ScopeInResponse,
    /// How errors come back: RFC 6749 status and body, or the vendor's own.
    pub error_style: ErrorStyle,
    /// Recorded error responses, keyed by OAuth error code
    /// (`invalid_grant`, `invalid_client`, ...). Bodies are verbatim from
    /// `crates/connect_vendor_mock/observations/<app>/token_error.json` or the docs.
    pub errors: BTreeMap<String, ErrorResponse>,
    /// Extra fields the vendor puts in a token response (Slack's
    /// `authed_user`, Google's `id_token`), as JSON values.
    #[serde(default)]
    pub extra_fields: BTreeMap<String, toml::Value>,
    /// The object of the token response the user's grant goes in, merged
    /// with `extra_fields`' entry of that name; the top level is then only
    /// `extra_fields`. Slack's combined install (`oauth.v2.access`) answers
    /// with the user's token under `authed_user` and its bot's at the top.
    #[serde(default)]
    pub grant_under: Option<String>,
    /// The vendor runs Cloudflare's workers-oauth-provider with its default
    /// `revokeExistingGrants`: tokens are `userId:grantId:secret`, and a new
    /// consent revokes the same user's older grants to the same client (for
    /// a CIMD client, the same client and redirect URI). The registry's
    /// `consent_revokes = "client_grants"` names these vendors and its
    /// sources.
    #[serde(default)]
    pub workers_oauth_provider: bool,
    /// Access tokens are JWTs whose payload is these claims, as JSON values
    /// (HighLevel's `authClass`, `authClassId`, `oauthMeta`): the vendor's
    /// API, and a connector, read the token's account from them. The mock
    /// signs nothing; its signature segment is the token's random part.
    #[serde(default)]
    pub jwt_claims: BTreeMap<String, toml::Value>,
}

/// The body format of a token response.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ResponseFormat {
    /// Always JSON.
    Json,
    /// `application/x-www-form-urlencoded` unless the request sends
    /// `Accept: application/json` (GitHub).
    FormUnlessAcceptJson,
}

/// Whether the vendor issues refresh tokens, and whether they rotate.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Refresh {
    /// No refresh token is issued.
    None,
    /// The same refresh token works until it expires or is revoked.
    Static,
    /// Each refresh returns a new refresh token; the old one dies after
    /// `rotation_grace_seconds`, and reusing it after that revokes the grant.
    Rotating,
}

/// Whether a token response carries the granted scopes, and in what form.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScopeInResponse {
    /// No `scope` field.
    Omitted,
    /// `scope` separated by spaces, as RFC 6749 has it.
    SpaceSeparated,
    /// `scope` separated by commas (Slack, GitHub).
    CommaSeparated,
}

/// How the token endpoint reports an error.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorStyle {
    /// HTTP 4xx with `{"error": ..., "error_description": ...}`.
    Rfc6749,
    /// HTTP 200 with `{"ok": false, "error": ...}` (Slack).
    OkFalse,
    /// HTTP 200 with an `error` field (GitHub's OAuth app flow). Written
    /// `error_with200`, or `error_with_200`.
    #[serde(alias = "error_with_200")]
    ErrorWith200,
}

/// One recorded error response of the token endpoint.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ErrorResponse {
    /// The HTTP status it came with.
    pub status: u16,
    /// Verbatim body, as JSON.
    pub body: toml::Value,
}

/// What the user can grant at the vendor's consent screen.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Scopes {
    /// What the user can grant: everything asked, or a subset (consent
    /// screens with checkboxes, like Google's granular consent).
    pub granted: Granted,
    /// Scopes the vendor adds on its own (`openid`, base scopes).
    #[serde(default)]
    pub always_added: Vec<String>,
    /// The authorize parameter the user's scopes come in. Slack's combined
    /// install takes them as `user_scope`; its `scope` is the bot's.
    #[serde(default = "default_requested_in")]
    pub requested_in: String,
}

fn default_requested_in() -> String {
    "scope".to_owned()
}

/// Whether the consent screen lets the user grant less than was asked.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Granted {
    /// The user grants every requested scope or none.
    AsRequested,
    /// The user may untick scopes (Google's granular consent).
    UserMayNarrow,
}

/// How the vendor's MCP endpoint or API limits and refuses requests.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Api {
    /// The vendor's per-token rate limit; `None` when it documents none.
    pub rate_limit: Option<RateLimit>,
    /// What a request with an expired or revoked access token gets.
    pub expired_token: ErrorWithHeader,
}

/// A fixed-window rate limit per access token, and the response it answers.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RateLimit {
    /// Requests allowed per window per token before the limit answers.
    pub requests: u32,
    /// The window's length, on the mock's clock.
    pub window_seconds: u64,
    /// The limited response's HTTP status.
    pub status: u16,
    /// Headers the limited response carries (name to value; `{seconds}` in a
    /// value is replaced with the time left in the window).
    pub headers: BTreeMap<String, String>,
    /// The limited response's body, as JSON; `None` is an empty body.
    pub body: Option<toml::Value>,
}

/// An error response with an optional `WWW-Authenticate` challenge.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ErrorWithHeader {
    /// The HTTP status.
    pub status: u16,
    /// The `WWW-Authenticate` value, with vendor URLs rewritten to the mock's
    /// origin; `None` sends no header.
    pub www_authenticate: Option<String>,
    /// The body, as JSON; `None` is an empty body.
    pub body: Option<toml::Value>,
}

/// The one read of a key-only REST API that Connect checks a pasted key with
/// (the registry's `api_key.check_url`). The mock issues one key, with the
/// vendor's prefix, and answers that read for it and refuses everything else.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ApiKey {
    /// Recorded answers: `crates/connect_vendor_mock/observations/<app>/api_key.json`, with
    /// the check URL, the vendor's refusal of a key it doesn't take (or of
    /// its own OAuth token), and the documented shape of an accepted read.
    pub observed: String,
    /// Every key starts with this: the registry's `prefix`. The mock's does.
    pub prefix: String,
}

/// Why a profile could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    /// The file or directory could not be read.
    #[error("reading {path}: {source}")]
    Read {
        /// The file or directory.
        path: PathBuf,
        /// The read error.
        source: std::io::Error,
    },
    /// The file is not a profile's TOML.
    #[error("parsing {path}: {source}")]
    Parse {
        /// The file.
        path: PathBuf,
        /// The parse error.
        source: toml::de::Error,
    },
    /// The profile parsed, but a value is not backed by its sources or its
    /// observation.
    #[error("{path}: {reason}")]
    Invalid {
        /// The file.
        path: PathBuf,
        /// What is wrong, in words.
        reason: String,
    },
}

/// `crates/connect_vendor_mock/profiles/`, from this crate's manifest.
pub fn profiles_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("profiles")
}

/// Loads and checks one profile file.
pub fn load_profile(path: &Path) -> Result<Profile, ProfileError> {
    let text = fs::read_to_string(path).map_err(|source| ProfileError::Read {
        path: path.to_owned(),
        source,
    })?;
    let profile: Profile = toml::from_str(&text).map_err(|source| ProfileError::Parse {
        path: path.to_owned(),
        source,
    })?;
    validate(path, &profile).map_err(|reason| ProfileError::Invalid {
        path: path.to_owned(),
        reason,
    })?;
    Ok(profile)
}

/// Every profile in `dir`, keyed by app id.
pub fn load_profiles(dir: &Path) -> Result<BTreeMap<String, Profile>, ProfileError> {
    let read = |source| ProfileError::Read {
        path: dir.to_owned(),
        source,
    };
    let mut profiles = BTreeMap::new();
    for entry in fs::read_dir(dir).map_err(read)? {
        let path = entry.map_err(read)?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "toml")
        {
            let profile = load_profile(&path)?;
            profiles.insert(profile.app.clone(), profile);
        }
    }
    Ok(profiles)
}

/// OAuth error codes a profile may key `token.errors` by without a recorded
/// observation: RFC 6749 (5.2 and 4.1.2.1), RFC 7591, RFC 6750, RFC 7009.
const OAUTH_ERROR_CODES: &[&str] = &[
    "invalid_request",
    "invalid_client",
    "invalid_grant",
    "unauthorized_client",
    "unsupported_grant_type",
    "invalid_scope",
    "access_denied",
    "unsupported_response_type",
    "server_error",
    "temporarily_unavailable",
    "invalid_redirect_uri",
    "invalid_client_metadata",
    "invalid_software_statement",
    "unapproved_software_statement",
    "invalid_token",
    "insufficient_scope",
    "unsupported_token_type",
];

/// Client authentication the mock's token endpoint can check.
pub(crate) const AUTH_METHODS: &[&str] = &["client_secret_basic", "client_secret_post", "none"];

fn validate(path: &Path, profile: &Profile) -> Result<(), String> {
    let stem = path.file_stem().and_then(|stem| stem.to_str());
    if stem != Some(profile.app.as_str()) {
        return Err(format!(
            "app is {:?}, but the file is named {:?}",
            profile.app,
            stem.unwrap_or_default()
        ));
    }
    if profile.sources.is_empty() {
        return Err("sources is empty: every value needs a doc URL or an observation".to_owned());
    }
    if profile
        .sources
        .iter()
        .any(|source| source.trim().is_empty())
    {
        return Err("sources has an empty entry".to_owned());
    }

    let observation = Observation::load(&profile.discovery.observed)?;
    validate_discovery(profile, &observation)?;
    validate_registration(profile, &observation)?;
    validate_token(profile, &observation)?;
    validate_api(&profile.api)?;
    validate_api_key(profile, &observation)
}

fn validate_discovery(profile: &Profile, observation: &Observation) -> Result<(), String> {
    let observed = &profile.discovery.observed;
    for endpoint in ["authorization_endpoint", "token_endpoint"] {
        if observation.endpoint_path(endpoint).is_none() {
            return Err(format!(
                "{observed}: authorization_server.{endpoint} is not a URL"
            ));
        }
    }
    if profile.discovery.api_only {
        return Ok(());
    }
    let Some(mcp) = observation.mcp_path() else {
        return Err(format!(
            "{observed}: mcp_url is not a URL, and discovery.api_only is false"
        ));
    };
    // Every vendor host becomes the one mock origin, so paths must not collide.
    for endpoint in [
        "authorization_endpoint",
        "token_endpoint",
        "registration_endpoint",
        "revocation_endpoint",
    ] {
        if observation.endpoint_path(endpoint).as_deref() == Some(mcp.as_str()) {
            return Err(format!(
                "{observed}: {endpoint} and mcp_url share the path {mcp}"
            ));
        }
    }
    Ok(())
}

fn validate_registration(profile: &Profile, observation: &Observation) -> Result<(), String> {
    let registration = &profile.registration;
    let methods = &registration.token_endpoint_auth_methods;
    if !methods
        .iter()
        .any(|method| AUTH_METHODS.contains(&method.as_str()))
    {
        return Err(format!(
            "registration.token_endpoint_auth_methods needs one of {AUTH_METHODS:?}"
        ));
    }
    let observed = &profile.discovery.observed;
    if registration
        .confidential_client_auth_methods
        .iter()
        .any(|method| !AUTH_METHODS.contains(&method.as_str()) || method == "none")
    {
        return Err("registration.confidential_client_auth_methods needs secret methods".into());
    }
    if profile.discovery.connection_id.as_ref().is_some_and(|id| {
        id.is_empty() || id.len() > 64 || !id.bytes().all(|byte| byte.is_ascii_alphanumeric())
    }) {
        return Err("discovery.connection_id must be one alphanumeric segment".into());
    }
    if profile.discovery.connection_id.is_some() && !profile.discovery.tenant_addressed {
        return Err("discovery.connection_id needs tenant_addressed".into());
    }
    match registration.kind {
        RegistrationKind::Dcr if observation.endpoint_path("registration_endpoint").is_none() => {
            Err(format!(
                "registration.kind is dcr, but {observed} has no registration_endpoint"
            ))
        }
        RegistrationKind::Cimd if !observation.supports_cimd() => Err(format!(
            "registration.kind is cimd, but {observed} does not set client_id_metadata_document_supported"
        )),
        _ => Ok(()),
    }
}

fn validate_token(profile: &Profile, observation: &Observation) -> Result<(), String> {
    let token = &profile.token;
    let observed_codes = observation.error_codes(&profile.discovery.observed);
    for (code, response) in &token.errors {
        if !OAUTH_ERROR_CODES.contains(&code.as_str()) && !observed_codes.contains(code) {
            return Err(format!(
                "token.errors.{code} is not an OAuth error code (RFC 6749, 7591, 6750, 7009) or a code in this app's observations"
            ));
        }
        if !(200..=599).contains(&response.status) {
            return Err(format!(
                "token.errors.{code}.status {} is not an HTTP status",
                response.status
            ));
        }
    }
    if let Some(code) = &token.unknown_client_refresh
        && !token.errors.contains_key(code)
    {
        return Err(format!(
            "token.unknown_client_refresh names {code}, which has no token.errors entry"
        ));
    }
    if token.access_token_lifetime_seconds == Some(0) {
        return Err("token.access_token_lifetime_seconds is 0; omit it for no expiry".to_owned());
    }
    if token.refresh_token_lifetime_seconds == Some(0) {
        return Err("token.refresh_token_lifetime_seconds is 0; omit it for no expiry".to_owned());
    }
    if token.refresh == Refresh::None && token.refresh_token_lifetime_seconds.is_some() {
        return Err(
            "token.refresh_token_lifetime_seconds is set, but token.refresh is none".to_owned(),
        );
    }
    if let Some(name) = &token.grant_under {
        if name.is_empty() {
            return Err("token.grant_under is empty".to_owned());
        }
        if token
            .extra_fields
            .get(name)
            .is_some_and(|value| !value.is_table())
        {
            return Err(format!(
                "token.grant_under names {name}, but token.extra_fields.{name} is not a table"
            ));
        }
    }
    if token.refresh != Refresh::Rotating && token.rotation_grace_seconds != 0 {
        return Err(
            "token.rotation_grace_seconds is set, but token.refresh is not rotating".to_owned(),
        );
    }
    Ok(())
}

fn validate_api(api: &Api) -> Result<(), String> {
    // 200 is an error status too, at a vendor that answers `{"ok": false}`.
    if !matches!(api.expired_token.status, 200 | 400..=599) {
        return Err(format!(
            "api.expired_token.status {} is not an error status",
            api.expired_token.status
        ));
    }
    if let Some(challenge) = &api.expired_token.www_authenticate
        && HeaderValue::from_str(challenge).is_err()
    {
        return Err("api.expired_token.www_authenticate is not a header value".to_owned());
    }
    let Some(limit) = &api.rate_limit else {
        return Ok(());
    };
    if limit.requests == 0 {
        return Err("api.rate_limit.requests is 0: every request would be limited".to_owned());
    }
    if limit.window_seconds == 0 {
        return Err("api.rate_limit.window_seconds is 0".to_owned());
    }
    if !(400..=599).contains(&limit.status) {
        return Err(format!(
            "api.rate_limit.status {} is not an error status",
            limit.status
        ));
    }
    for (name, value) in &limit.headers {
        if HeaderName::from_bytes(name.as_bytes()).is_err() {
            return Err(format!(
                "api.rate_limit.headers: {name:?} is not a header name"
            ));
        }
        if HeaderValue::from_str(&value.replace("{seconds}", "1")).is_err() {
            return Err(format!(
                "api.rate_limit.headers.{name} is not a header value"
            ));
        }
    }
    Ok(())
}

fn validate_api_key(profile: &Profile, observation: &Observation) -> Result<(), String> {
    let Some(api_key) = &profile.api_key else {
        return Ok(());
    };
    if api_key.prefix.trim().is_empty() {
        return Err("api_key.prefix is empty".to_owned());
    }
    let observed = ApiKeyObservation::load(&api_key.observed)?;
    let path = observed.path();
    let paths = [
        "authorization_endpoint",
        "token_endpoint",
        "registration_endpoint",
        "revocation_endpoint",
    ]
    .into_iter()
    .filter_map(|endpoint| observation.endpoint_path(endpoint))
    .chain(observation.mcp_path());
    if path == "/"
        || path.starts_with(CONTROL_PREFIX)
        || paths.into_iter().any(|other| other == path)
    {
        return Err(format!(
            "{}: check_url's path {path} is the root, the control API's, or one of the vendor's OAuth or MCP paths",
            api_key.observed
        ));
    }
    Ok(())
}
