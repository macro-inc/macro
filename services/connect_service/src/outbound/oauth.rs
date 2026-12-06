use chrono::{Duration, Utc};
use connect_registry::{
    ApiOAuth, ApiTokenRequest, ApiTokenResponse, CLIENT_ID_PLACEHOLDER, Revocation,
};
use std::{collections::BTreeMap, sync::Arc};

use rmcp::transport::auth::{
    AuthError, AuthorizationManager, AuthorizationMetadata, InMemoryStateStore, OAuthClientConfig,
    OAuthHttpClient, OAuthHttpClientError, OAuthHttpClientFuture, OAuthHttpRedirectPolicy,
    OAuthHttpRequest, StateStore as _,
};

mod discovery;
use url::Url;
use zeroize::{Zeroize as _, Zeroizing};

use super::{
    USER_AGENT,
    vendor::{self, VendorFailure, retry_transient},
};
use crate::domain::{
    Error, Grant,
    oauth::{
        ApiExchange, ApiKeyCheck, Authorization, Client, Metadata, OAuthProvider, RefreshError,
        RevokeError, SlackInstall,
    },
};

const OAUTH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
const MAX_OAUTH_BODY_BYTES: usize = 1024 * 1024;
const CLIENT_CHECK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
const OFFLINE_ACCESS: &str = "offline_access";
const REVOKE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
const API_KEY_CHECK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

pub struct VendorOAuth {
    http: reqwest::Client,
    rmcp_http: Arc<RmcpHttp>,
}

/// rmcp's OAuth HTTP client with Connect's User-Agent; honors the redirect
/// policy rmcp asks for, and caps bodies like rmcp's own client.
struct RmcpHttp {
    follow: reqwest::Client,
    stop: reqwest::Client,
}

impl RmcpHttp {
    fn new() -> Result<Self, reqwest::Error> {
        let builder = || {
            reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .timeout(OAUTH_TIMEOUT)
        };
        Ok(Self {
            follow: builder().build()?,
            stop: builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
        })
    }
}

impl RmcpHttp {
    async fn send(
        &self,
        request: http::Request<Vec<u8>>,
        follow: bool,
    ) -> Result<http::Response<Vec<u8>>, OAuthHttpClientError> {
        let client = if follow { &self.follow } else { &self.stop };
        let request = reqwest::Request::try_from(request).map_err(http_error)?;
        let mut response = client.execute(request).await.map_err(http_error)?;
        let mut builder = http::Response::builder()
            .status(response.status())
            .version(response.version());
        for (name, value) in response.headers() {
            builder = builder.header(name, value);
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(http_error)? {
            if body.len() + chunk.len() > MAX_OAUTH_BODY_BYTES {
                return Err("OAuth response body too large".into());
            }
            body.extend_from_slice(&chunk);
        }
        builder.body(body).map_err(http_error)
    }
}

impl OAuthHttpClient for RmcpHttp {
    fn execute(&self, request: OAuthHttpRequest) -> OAuthHttpClientFuture<'_> {
        Box::pin(async move {
            let OAuthHttpRequest {
                request,
                redirect_policy,
                ..
            } = request;
            self.send(request, redirect_policy != OAuthHttpRedirectPolicy::Stop)
                .await
        })
    }
}

fn http_error(error: impl std::fmt::Display) -> OAuthHttpClientError {
    error.to_string().into()
}

/// Metadata Connect may act on: its issuer is the server it was fetched
/// from (RFC 8414 section 3.3, by origin: vendors publish path-suffixed
/// documents for a bare issuer), and it sends the browser, the code and the
/// client secret only over HTTPS (OAuth 2.1 section 1.5), loopback aside.
fn check_metadata(metadata: &AuthorizationMetadata, fetched_from: Option<&Url>) -> bool {
    let issuer_ok = match (&metadata.issuer, fetched_from) {
        (Some(issuer), _) if issuer.chars().any(char::is_control) => false,
        (Some(issuer), Some(fetched_from)) => {
            Url::parse(issuer).is_ok_and(|issuer| issuer.origin() == fetched_from.origin())
        }
        _ => true,
    };
    issuer_ok
        && secure_endpoint(&metadata.authorization_endpoint)
        && secure_endpoint(&metadata.token_endpoint)
        && metadata
            .registration_endpoint
            .as_deref()
            .is_none_or(secure_endpoint)
}

fn secure_endpoint(endpoint: &str) -> bool {
    let Ok(url) = Url::parse(endpoint) else {
        return false;
    };
    match url.scheme() {
        "https" => url.host().is_some(),
        "http" => match url.host() {
            Some(url::Host::Domain(domain)) => domain == "localhost",
            Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
            None => false,
        },
        _ => false,
    }
}

#[derive(serde::Deserialize)]
struct TokenBody {
    access_token: String,
    refresh_token: Option<String>,
    token_type: Option<String>,
    expires_in: Option<i64>,
    scope: Option<String>,
}

/// How long the refresh token in a token answer lasts, when the vendor says:
/// `refresh_token_expires_in` (GitHub's) or `refresh_expires_in`
/// (Keycloak's), in seconds. Read apart from [`TokenBody`] so that a field
/// RFC 6749 doesn't define, repeated or of an odd type, never fails a grant.
fn refresh_lifetime(bytes: &[u8]) -> Option<Duration> {
    let answer =
        serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(bytes).ok()?;
    ["refresh_token_expires_in", "refresh_expires_in"]
        .iter()
        .find_map(|name| answer.get(*name)?.as_i64())
        .and_then(Duration::try_seconds)
}

impl Drop for TokenBody {
    fn drop(&mut self) {
        self.access_token.zeroize();
        if let Some(value) = &mut self.refresh_token {
            value.zeroize();
        }
    }
}

impl TokenBody {
    /// `refresh_lifetime` is what the answer said of its refresh token
    /// ([`refresh_lifetime`]).
    fn into_grant(
        mut self,
        fallback_refresh: Option<&str>,
        fallback_scopes: &[String],
        refresh_lifetime: Option<Duration>,
    ) -> Result<Grant, Error> {
        // RFC 6749 appendix A.12: an access token is at least one character.
        if self.access_token.is_empty() {
            return Err(Error::OAuth);
        }
        // Airtable documents "Bearer " with a trailing space.
        let mut token_type = self
            .token_type
            .take()
            .map(|value| value.trim().to_owned())
            .unwrap_or_else(|| "Bearer".into());
        // Slack names its bearer tokens by whose they are.
        if token_type == "user" {
            token_type = "Bearer".into();
        }
        if !token_type.eq_ignore_ascii_case("Bearer") {
            return Err(Error::OAuth);
        }
        let expires_at = self
            .expires_in
            .map(|seconds| {
                Duration::try_seconds(seconds)
                    .and_then(|ttl| Utc::now().checked_add_signed(ttl))
                    .ok_or(Error::OAuth)
            })
            .transpose()?;
        // Only a refresh token this answer issued has the lifetime it names;
        // one kept from before doesn't roll, so refreshing early can't help.
        let refresh_by = self
            .refresh_token
            .as_ref()
            .and(refresh_lifetime)
            .and_then(|lifetime| crate::domain::refresh_by(Utc::now(), lifetime));
        Ok(Grant {
            access_token: std::mem::take(&mut self.access_token),
            refresh_token: self
                .refresh_token
                .take()
                .or_else(|| fallback_refresh.map(str::to_owned)),
            token_type,
            expires_at,
            scopes: self
                .scope
                .take()
                // GitHub joins granted scopes with commas.
                .map(|value| {
                    value
                        .split(|ch: char| ch.is_whitespace() || ch == ',')
                        .filter(|scope| !scope.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_else(|| fallback_scopes.to_vec()),
            refresh_by,
        })
    }
}

/// A token in a vendor's answer that isn't the grant's, wiped when dropped.
#[derive(serde::Deserialize)]
#[serde(transparent)]
struct SecretField(String);

impl Drop for SecretField {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

/// Slack's `oauth.v2.access`: the user's grant under `authed_user`; the top
/// level is the workspace's bot, when the install added one.
/// <https://docs.slack.dev/reference/methods/oauth.v2.access>
#[derive(serde::Deserialize)]
struct SlackV2Body {
    ok: Option<bool>,
    authed_user: Option<SlackAuthedUser>,
    token_type: Option<String>,
    access_token: Option<SecretField>,
    team: Option<SlackTeam>,
}

#[derive(serde::Deserialize)]
struct SlackAuthedUser {
    id: Option<String>,
    #[serde(flatten)]
    grant: TokenBody,
}

#[derive(serde::Deserialize)]
struct SlackTeam {
    id: Option<String>,
}

impl SlackV2Body {
    /// The user's grant, and the bot when the top level is a whole one.
    fn into_exchange(self, api: &ApiOAuth) -> Result<ApiExchange, Error> {
        if self.ok == Some(false) {
            return Err(Error::OAuth);
        }
        let user = self.authed_user.ok_or(Error::OAuth)?;
        let grant = split_scopes(api, user.grant.into_grant(None, &api.scopes, None)?);
        let team_id = self.team.and_then(|team| team.id);
        // Slack's one user token per Slack user, app and workspace.
        let account = match (&team_id, &user.id) {
            (Some(team), Some(slack_user)) if !team.is_empty() && !slack_user.is_empty() => {
                Some(format!("{team}:{slack_user}"))
            }
            _ => None,
        };
        let workspace = team_id.clone().filter(|team| !team.is_empty());
        let slack_install = match (
            self.token_type.as_deref(),
            self.access_token,
            team_id,
            user.id,
        ) {
            (Some("bot"), Some(mut token), Some(team_id), Some(slack_user_id))
                if !token.0.is_empty() && !team_id.is_empty() && !slack_user_id.is_empty() =>
            {
                Some(SlackInstall {
                    team_id,
                    slack_user_id,
                    token: Zeroizing::new(std::mem::take(&mut token.0)),
                })
            }
            _ => None,
        };
        Ok(ApiExchange {
            grant,
            slack_install,
            account,
            workspace,
        })
    }
}

/// The vendor user's id in a token answer: the `sub` of its OpenID Connect ID
/// token, when the consent asked for `openid`. Read apart from the grant, so
/// an odd `id_token` never fails the grant. It came straight from the token
/// endpoint over TLS, so it needs no signature check (OpenID Connect Core
/// 3.1.3.7).
fn answer_subject(bytes: &[u8]) -> Option<String> {
    let mut answer: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let serde_json::Value::String(token) = answer.get_mut("id_token")?.take() else {
        return None;
    };
    let token = SecretField(token);
    id_token_subject(&token.0)
}

/// The `sub` claim of an ID token, read without checking its signature.
fn id_token_subject(token: &str) -> Option<String> {
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    #[derive(serde::Deserialize)]
    struct Claims {
        sub: Option<String>,
    }
    let payload = token.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    serde_json::from_slice::<Claims>(&bytes)
        .ok()?
        .sub
        .filter(|sub| !sub.is_empty())
}

#[derive(serde::Deserialize)]
struct TokenError {
    #[serde(default)]
    error: String,
    error_description: Option<String>,
    message: Option<String>,
}

impl TokenError {
    /// The vendor's OAuth error code, for the refresh span: what it said
    /// when it refused a grant (invalid_grant, invalid_client), so a dead
    /// grant says which. Only a short code-shaped string: a vendor's prose or
    /// an echoed token never reaches a log.
    fn code(&self) -> Option<&str> {
        let code = self.error.as_str();
        (!code.is_empty()
            && code.len() <= 64
            && code.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"_.-".contains(&byte)
            }))
        .then_some(code)
    }

    /// The vendor won't refresh this grant again. Attio answers a dead
    /// refresh token with invalid_request about the refresh_token parameter,
    /// not the RFC's invalid_grant. Google answers a refresh token issued to
    /// a different OAuth client with unauthorized_client: Connect's client
    /// for the app changed since the user consented, and only a new consent
    /// mints a token this client may refresh.
    fn dead_grant(&self) -> bool {
        self.error == "invalid_grant"
            || self.error == "unauthorized_client"
            || (self.error == "invalid_request"
                && self
                    .error_description
                    .as_deref()
                    .is_some_and(|description| description.contains("refresh_token")))
    }

    /// The vendor no longer knows the client. For a client it registered for
    /// us (DCR) that's final: its grants need a new consent, which registers
    /// again. The same for a customer's own client: they deleted it or
    /// changed its secret. Supabase answers a forgotten client with only a message.
    fn forgot_client(&self) -> bool {
        matches!(
            self.error.as_str(),
            "invalid_client" | "unauthorized_client"
        ) || self.message.as_deref() == Some("client_id: Invalid UUID")
    }
}

/// Whether a vendor's final answer to a refresh (anything but a success, a
/// 408, a 429 or a 5xx) ends the grant, so its user must consent again.
///
/// A client error naming a dead grant does (see [`TokenError::dead_grant`]),
/// and so does one naming a forgotten client the vendor registered for us or
/// the customer brought. Any other error code keeps its meaning: Connect's
/// request or own client was wrong, or the vendor says to try later
/// (`temporarily_unavailable`, `slow_down`), and no consent fixes that.
/// A refusal with no error code at all (HighLevel's `"UnAuthorized!"`, a
/// framework's `{"statusCode":400,"message":...}`) ends the grant too: the
/// vendor refused, and the same request won't get another answer. Left active, the
/// grant would fail every export as a 502 and never ask for a new consent.
/// Except a 401 to Connect's own client, which is how a token endpoint
/// refuses the client's credentials: Connect's to fix. A body that isn't JSON
/// (a proxy's page) says nothing about the grant.
fn refusal_ends_grant(
    status: reqwest::StatusCode,
    body: Option<&TokenError>,
    kind: connect_registry::ClientRegistration,
) -> bool {
    use connect_registry::ClientRegistration::{CustomerApp, Dcr};
    let Some(body) = body else {
        return false;
    };
    if !status.is_client_error() {
        return false;
    }
    let vendors_client = matches!(kind, Dcr | CustomerApp);
    if body.dead_grant() || (vendors_client && body.forgot_client()) {
        return true;
    }
    if body.code().is_some() {
        return false;
    }
    status != reqwest::StatusCode::UNAUTHORIZED || vendors_client
}

/// RFC 7591 registration for a confidential client.
#[derive(serde::Serialize)]
struct Registration<'a> {
    client_name: &'a str,
    redirect_uris: [&'a str; 1],
    grant_types: [&'a str; 2],
    response_types: [&'a str; 1],
    token_endpoint_auth_method: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    scope: Option<String>,
}

#[derive(serde::Deserialize)]
struct Registered {
    client_id: String,
    client_secret: Option<String>,
}

impl Drop for Registered {
    fn drop(&mut self) {
        if let Some(value) = &mut self.client_secret {
            value.zeroize();
        }
    }
}

impl VendorOAuth {
    pub fn new() -> Result<Self, Error> {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(OAUTH_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| Error::OAuth)?;
        let rmcp_http = Arc::new(RmcpHttp::new().map_err(|_| Error::OAuth)?);
        Ok(Self { http, rmcp_http })
    }

    // GitHub's token endpoint answers form-encoded unless asked for JSON.
    fn token_request(&self, url: &str) -> reqwest::RequestBuilder {
        self.http
            .post(url)
            .header(reqwest::header::ACCEPT, "application/json")
    }

    /// rmcp's manager for the server, with its authorization server's
    /// metadata discovered and checked.
    async fn discover_checked(
        &self,
        server_url: &str,
    ) -> Result<(AuthorizationManager, AuthorizationMetadata), Error> {
        let base_url = Url::parse(server_url).map_err(|_| Error::OAuth)?;
        let manager = AuthorizationManager::new_with_oauth_http_client(
            base_url.clone(),
            self.rmcp_http.clone(),
        )
        .await
        .map_err(|_| Error::OAuth)?;
        let discovery::Discovered {
            metadata,
            fetched_from,
        } = discovery::discover(&self.rmcp_http, &base_url)
            .await
            .map_err(|_| Error::OAuth)?;
        if !check_metadata(&metadata, fetched_from.as_ref()) {
            tracing::warn!("vendor's authorization server metadata refused");
            return Err(Error::OAuth);
        }
        Ok((manager, metadata))
    }

    async fn manager(
        &self,
        server_url: &str,
        client: Option<&Client>,
        redirect_uri: &str,
    ) -> Result<(AuthorizationManager, AuthorizationMetadata), Error> {
        let (mut manager, metadata) = self.discover_checked(server_url).await?;
        manager.set_metadata(metadata.clone());
        if let Some(client) = client {
            let mut config = OAuthClientConfig::new(&client.id, redirect_uri);
            if let Some(secret) = &client.secret {
                config = config.with_client_secret(secret.to_string());
            }
            manager.configure_client(config).map_err(|_| Error::OAuth)?;
        }
        Ok((manager, metadata))
    }

    /// rmcp registers only public clients; a server that doesn't take them
    /// gets a confidential one with a method it lists.
    async fn register_confidential(
        &self,
        metadata: &AuthorizationMetadata,
        redirect_uri: &str,
        scopes: &[String],
        method: &str,
    ) -> Result<Client, Error> {
        let endpoint = metadata
            .registration_endpoint
            .as_deref()
            .ok_or(Error::OAuth)?;
        let request = self.rmcp_http.follow.post(endpoint).json(&Registration {
            client_name: "Macro Connect",
            redirect_uris: [redirect_uri],
            grant_types: ["authorization_code", "refresh_token"],
            response_types: ["code"],
            token_endpoint_auth_method: method,
            scope: (!scopes.is_empty()).then(|| scopes.join(" ")),
        });
        let response = send_retrying(request).await.map_err(|failed| {
            if let Failed::Answered(response, _) = &failed {
                tracing::warn!(status = %response.status(), "vendor client registration failed");
            }
            Error::OAuth
        })?;
        let mut registered: Registered = response.json().await.map_err(|_| Error::OAuth)?;
        Ok(Client {
            id: std::mem::take(&mut registered.client_id),
            secret: registered
                .client_secret
                .take()
                .filter(|secret| !secret.is_empty())
                .map(Zeroizing::new),
            kind: connect_registry::ClientRegistration::Dcr,
        })
    }
}

#[async_trait::async_trait]
impl OAuthProvider for VendorOAuth {
    #[tracing::instrument(name = "connect.oauth.discover", skip_all, err)]
    async fn discover(&self, server_url: &str) -> Result<Metadata, Error> {
        let (_, metadata) = self.discover_checked(server_url).await?;
        let issuer = metadata.issuer.ok_or(Error::OAuth)?;
        let supports_cimd = metadata
            .additional_fields
            .get("client_id_metadata_document_supported")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        Ok(Metadata {
            issuer,
            supports_cimd,
            supports_dcr: metadata.registration_endpoint.is_some(),
        })
    }

    #[tracing::instrument(name = "connect.oauth.register", skip_all, err)]
    async fn register(
        &self,
        server_url: &str,
        redirect_uri: &str,
        scopes: &[String],
    ) -> Result<Client, Error> {
        let (manager, metadata) = self.manager(server_url, None, redirect_uri).await?;
        if let Some(method) = confidential_auth_method(&metadata) {
            return self
                .register_confidential(&metadata, redirect_uri, scopes, method)
                .await;
        }
        let scope_refs: Vec<&str> = scopes.iter().map(String::as_str).collect();
        // A registration the vendor failed is sent again; one it took before
        // failing leaves an unused client at the vendor, which is harmless.
        let manager = tokio::sync::Mutex::new(manager);
        let (result, _) = retry_transient(
            || async {
                manager
                    .lock()
                    .await
                    .register_client("Macro Connect", redirect_uri, &scope_refs)
                    .await
            },
            |error| registration_failure(error).is_transient(),
        )
        .await;
        let config = result.map_err(|error| {
            tracing::warn!(%error, "vendor client registration failed");
            Error::OAuth
        })?;
        Ok(Client {
            id: config.client_id,
            secret: config.client_secret.map(Zeroizing::new),
            kind: connect_registry::ClientRegistration::Dcr,
        })
    }

    #[tracing::instrument(name = "connect.api_key.check", skip_all, fields(status))]
    async fn check_api_key(&self, check_url: &str, key: &str) -> ApiKeyCheck {
        // The key goes in a header, never the URL; `http` follows no
        // redirect, so it reaches no host but the check URL's. A transport
        // error goes unlogged: the check URL is all it could name.
        let Ok(response) = self
            .http
            .get(check_url)
            .bearer_auth(key)
            .timeout(API_KEY_CHECK_TIMEOUT)
            .send()
            .await
        else {
            return ApiKeyCheck::Failed;
        };
        let status = response.status();
        tracing::Span::current().record("status", status.as_u16());
        if status.is_success() {
            ApiKeyCheck::Accepted
        } else if matches!(
            status,
            reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN
        ) {
            ApiKeyCheck::Refused
        } else {
            tracing::warn!(status = %status, "vendor couldn't check an API key");
            ApiKeyCheck::Failed
        }
    }

    #[tracing::instrument(name = "connect.oauth.client_check", skip_all)]
    async fn rejects_client(&self, authorization_url: &str) -> bool {
        let Ok(response) = self
            .http
            .get(authorization_url)
            .timeout(CLIENT_CHECK_TIMEOUT)
            .send()
            .await
        else {
            return false;
        };
        let status = response.status().as_u16();
        if !matches!(status, 400 | 401 | 404 | 422) {
            return false;
        }
        let Ok(body) = response.text().await else {
            return false;
        };
        body.to_ascii_lowercase().contains("client")
    }

    #[tracing::instrument(name = "connect.oauth.authorization_url", skip_all, err)]
    async fn authorize(
        &self,
        server_url: &str,
        redirect_uri: &str,
        client: &Client,
        scopes: &[String],
    ) -> Result<Authorization, Error> {
        let (mut manager, metadata) = self.manager(server_url, Some(client), redirect_uri).await?;
        let state_store = InMemoryStateStore::new();
        manager.set_state_store(state_store.clone());
        let refs = scopes_to_request(scopes, metadata.scopes_supported.as_deref());
        let url = manager
            .get_authorization_url(&refs)
            .await
            .map_err(|_| Error::OAuth)?;
        let state = Url::parse(&url)
            .map_err(|_| Error::OAuth)?
            .query_pairs()
            .find(|(key, _)| key == "state")
            .map(|(_, value)| value.into_owned())
            .ok_or(Error::OAuth)?;
        let stored = state_store
            .load(&state)
            .await
            .map_err(|_| Error::OAuth)?
            .ok_or(Error::OAuth)?;
        Ok(Authorization {
            url,
            state,
            verifier: Zeroizing::new(stored.pkce_verifier),
        })
    }

    #[tracing::instrument(name = "connect.oauth.exchange", skip_all, err)]
    async fn exchange(
        &self,
        server_url: &str,
        redirect_uri: &str,
        client: &Client,
        verifier: &str,
        code: &str,
        requested_scopes: &[String],
    ) -> Result<ApiExchange, Error> {
        let (_, metadata) = self.discover_checked(server_url).await?;
        let mut form = vec![
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("client_id", client.id.as_str()),
            ("code_verifier", verifier),
            ("resource", server_url),
        ];
        let mut request = self.token_request(&metadata.token_endpoint);
        if let Some(secret) = &client.secret {
            if secret_post(&metadata) {
                form.push(("client_secret", secret.as_str()));
            } else {
                request = request.basic_auth(&client.id, Some(secret.as_str()));
            }
        }
        let response = send_retrying(request.form(&form))
            .await
            .map_err(|_| Error::OAuth)?;
        let bytes = response.bytes().await.map_err(|_| Error::OAuth)?;
        let account = answer_subject(&bytes);
        let body: TokenBody = serde_json::from_slice(&bytes).map_err(|_| Error::OAuth)?;
        Ok(ApiExchange {
            grant: body.into_grant(None, requested_scopes, refresh_lifetime(&bytes))?,
            slack_install: None,
            account,
            workspace: None,
        })
    }

    #[tracing::instrument(
        name = "connect.oauth.refresh_http",
        skip_all,
        fields(outcome, vendor_status, vendor_retry_after, vendor_error),
        err
    )]
    async fn refresh(
        &self,
        server_url: &str,
        _redirect_uri: &str,
        client: &Client,
        grant: &Grant,
    ) -> Result<Grant, RefreshError> {
        let refresh_token = grant
            .refresh_token
            .as_deref()
            .ok_or(RefreshError::InvalidGrant)?;
        let (_, metadata) = self
            .discover_checked(server_url)
            .await
            .map_err(RefreshError::Other)?;
        let mut form = vec![
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client.id.as_str()),
        ];
        let mut request = self.token_request(&metadata.token_endpoint);
        if let Some(secret) = &client.secret {
            if secret_post(&metadata) {
                form.push(("client_secret", secret.as_str()));
            } else {
                request = request.basic_auth(&client.id, Some(secret.as_str()));
            }
        }
        let response = request
            .form(&form)
            .send()
            .await
            .map_err(|error| unanswered(&error))?;
        let status = response.status();
        if let Some(failure) = vendor::of_response(&response) {
            record_vendor_status(&response);
            if failure.is_transient() {
                return Err(unavailable(vendor::retry_after(&response)));
            }
            let body = response.json::<TokenError>().await.ok();
            return Err(refused(status, body.as_ref(), client.kind));
        }
        let refreshed = response
            .bytes()
            .await
            .map_err(|_| RefreshError::Other(Error::OAuth))
            .and_then(|bytes| {
                serde_json::from_slice::<TokenBody>(&bytes)
                    .map_err(|_| RefreshError::Other(Error::OAuth))?
                    .into_grant(
                        grant.refresh_token.as_deref(),
                        &grant.scopes,
                        refresh_lifetime(&bytes),
                    )
                    .map_err(RefreshError::Other)
            });
        tracing::Span::current().record(
            "outcome",
            if refreshed.is_ok() {
                "refreshed"
            } else {
                "error"
            },
        );
        refreshed
    }

    #[tracing::instrument(name = "connect.oauth.api_exchange", skip_all, err)]
    async fn api_exchange(
        &self,
        api: &ApiOAuth,
        redirect_uri: &str,
        client: &Client,
        code: &str,
    ) -> Result<ApiExchange, Error> {
        let request = api_token_request(
            self.token_request(&api.token_url),
            api,
            client,
            vec![
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", redirect_uri),
            ],
        )?;
        let response = send_retrying(request).await.map_err(|_| Error::OAuth)?;
        match api.token_response {
            ApiTokenResponse::Standard => {
                let bytes = response.bytes().await.map_err(|_| Error::OAuth)?;
                let account = answer_subject(&bytes);
                let body: TokenBody = serde_json::from_slice(&bytes).map_err(|_| Error::OAuth)?;
                let grant = body.into_grant(None, &api.scopes, refresh_lifetime(&bytes))?;
                Ok(ApiExchange {
                    grant: split_scopes(api, grant),
                    slack_install: None,
                    account,
                    workspace: None,
                })
            }
            ApiTokenResponse::SlackV2 => {
                let body: SlackV2Body = response.json().await.map_err(|_| Error::OAuth)?;
                body.into_exchange(api)
            }
        }
    }

    #[tracing::instrument(
        name = "connect.oauth.api_refresh",
        skip_all,
        fields(outcome, vendor_status, vendor_retry_after, vendor_error),
        err
    )]
    async fn api_refresh(
        &self,
        api: &ApiOAuth,
        client: &Client,
        grant: &Grant,
    ) -> Result<Grant, RefreshError> {
        let refresh_token = grant
            .refresh_token
            .as_deref()
            .ok_or(RefreshError::InvalidGrant)?;
        let response = api_token_request(
            self.token_request(&api.token_url),
            api,
            client,
            vec![
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
            ],
        )
        .map_err(RefreshError::Other)?
        .send()
        .await
        .map_err(|error| unanswered(&error))?;
        let status = response.status();
        if let Some(failure) = vendor::of_response(&response) {
            record_vendor_status(&response);
            if failure.is_transient() {
                return Err(unavailable(vendor::retry_after(&response)));
            }
            let body = response.json::<TokenError>().await.ok();
            return Err(refused(status, body.as_ref(), client.kind));
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|_| RefreshError::Other(Error::OAuth))?;
        let refreshed = refreshed_body(api, &bytes)
            .ok_or(RefreshError::Other(Error::OAuth))
            .and_then(|body| {
                body.into_grant(
                    grant.refresh_token.as_deref(),
                    &grant.scopes,
                    refresh_lifetime(&bytes),
                )
                .map_err(RefreshError::Other)
            })
            .map(|grant| split_scopes(api, grant));
        tracing::Span::current().record(
            "outcome",
            if refreshed.is_ok() {
                "refreshed"
            } else {
                "error"
            },
        );
        refreshed
    }

    async fn revoke(
        &self,
        style: Revocation,
        revocation_url: &str,
        grant: &Grant,
        client: Option<&Client>,
    ) -> Result<(), RevokeError> {
        // Tokens go in the body or a header, never the URL: a transport error
        // can print the URL.
        let (token, hint) = match grant.refresh_token.as_deref() {
            Some(refresh) => (refresh, "refresh_token"),
            None => (grant.access_token.as_str(), "access_token"),
        };
        let access = grant.access_token.as_str();
        let request = match style {
            Revocation::Token | Revocation::Slack => {
                self.http.post(revocation_url).form(&[("token", token)])
            }
            Revocation::Rfc7009 => {
                let client = client.ok_or(RevokeError::NoClient)?;
                let mut form = vec![("token", token), ("token_type_hint", hint)];
                let mut request = self.http.post(revocation_url);
                match &client.secret {
                    // RFC 6749 2.3.1: each half form-encoded before Basic.
                    Some(secret) => {
                        let secret = Zeroizing::new(form_encoded(secret));
                        request =
                            request.basic_auth(form_encoded(&client.id), Some(secret.as_str()));
                    }
                    None => form.push(("client_id", client.id.as_str())),
                }
                request.form(&form)
            }
            Revocation::Meta => self.http.delete(revocation_url).bearer_auth(access),
            Revocation::Bearer => self.http.post(revocation_url).bearer_auth(access),
            Revocation::JsonBasic => {
                let client = client.ok_or(RevokeError::NoClient)?;
                let secret = client.secret.as_ref().ok_or(RevokeError::NoClient)?;
                self.http
                    .post(revocation_url)
                    .basic_auth(&client.id, Some(secret.as_str()))
                    .json(&serde_json::json!({ "token": access }))
            }
            Revocation::Github => {
                let client = client.ok_or(RevokeError::NoClient)?;
                let secret = client.secret.as_ref().ok_or(RevokeError::NoClient)?;
                let url = revocation_url.replace(CLIENT_ID_PLACEHOLDER, &form_encoded(&client.id));
                self.http
                    .delete(url)
                    .basic_auth(&client.id, Some(secret.as_str()))
                    .header(reqwest::header::ACCEPT, "application/vnd.github+json")
                    .json(&serde_json::json!({ "access_token": access }))
            }
        };
        // A revocation is safe to send again: the grant ends either way.
        let response = send_retrying(request.timeout(REVOKE_TIMEOUT))
            .await
            .map_err(|failed| match failed {
                Failed::Unanswered(_) => RevokeError::Unreachable,
                Failed::Answered(response, _) => RevokeError::Rejected(response.status().as_u16()),
            })?;
        // Slack's ok:false is an answer, never tried again.
        if style == Revocation::Slack {
            #[derive(serde::Deserialize)]
            struct SlackAnswer {
                ok: bool,
            }
            let answer: SlackAnswer = response.json().await.map_err(|_| RevokeError::Declined)?;
            if !answer.ok {
                return Err(RevokeError::Declined);
            }
        }
        Ok(())
    }
}

fn form_encoded(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

/// The user's grant in a refresh answer. Slack's rotation answers in the
/// install's shape when it has `authed_user`; never the bot's token, though.
fn refreshed_body(api: &ApiOAuth, bytes: &[u8]) -> Option<TokenBody> {
    if api.token_response == ApiTokenResponse::SlackV2
        && let Ok(SlackV2Body {
            authed_user: Some(user),
            ..
        }) = serde_json::from_slice::<SlackV2Body>(bytes)
    {
        return Some(user.grant);
    }
    serde_json::from_slice(bytes).ok()
}

/// A vendor that joins scopes with something other than a space in the
/// authorize URL answers with them joined the same way (Slack's commas).
fn split_scopes(api: &ApiOAuth, mut grant: Grant) -> Grant {
    let separator = api.scope_separator.trim();
    if !separator.is_empty() {
        grant.scopes = grant
            .scopes
            .iter()
            .flat_map(|scope| scope.split(separator))
            .filter(|scope| !scope.is_empty())
            .map(str::to_owned)
            .collect();
    }
    grant
}

/// A failed token answer's status, and its Retry-After when it sent one
/// (seconds or a date, at most 64 characters): Exa answers refreshes with a
/// 429 now and then, and this says how long it asked Connect to wait before
/// the next try.
fn record_vendor_status(response: &reqwest::Response) {
    let span = tracing::Span::current();
    span.record("vendor_status", response.status().as_u16());
    if let Some(retry_after) = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .filter(|value| value.len() <= 64)
    {
        span.record("vendor_retry_after", retry_after);
    }
}

/// The vendor's token endpoint failed rather than refused: no answer (a
/// connection error or timeout), a 408, a 429 or a 5xx, whatever its body
/// says. The grant stands and the domain may try again, after the wait the
/// vendor asked for (`retry_after`) when it sent one.
fn unavailable(retry_after: Option<std::time::Duration>) -> RefreshError {
    tracing::Span::current().record("outcome", "unavailable");
    RefreshError::Unavailable { retry_after }
}

/// The vendor's final answer to a refresh, as the refresh span records it:
/// its error code, or `unreadable` (`none` without one) when it named none a
/// log may carry, and whether it ended the grant ([`refusal_ends_grant`]).
fn refused(
    status: reqwest::StatusCode,
    body: Option<&TokenError>,
    kind: connect_registry::ClientRegistration,
) -> RefreshError {
    let span = tracing::Span::current();
    span.record(
        "vendor_error",
        match body {
            None => "unreadable",
            Some(body) if body.error.is_empty() => "none",
            Some(body) => body.code().unwrap_or("unreadable"),
        },
    );
    if refusal_ends_grant(status, body, kind) {
        span.record("outcome", "invalid_grant");
        return RefreshError::InvalidGrant;
    }
    span.record("outcome", "error");
    RefreshError::Other(Error::OAuth)
}

/// A refresh request that got no answer: unavailable, unless reqwest
/// couldn't build it, which no new try fixes.
fn unanswered(error: &reqwest::Error) -> RefreshError {
    if vendor::of_transport(error).is_transient() {
        return unavailable(None);
    }
    tracing::Span::current().record("outcome", "error");
    RefreshError::Other(Error::OAuth)
}

/// Why a request to a vendor didn't succeed.
enum Failed {
    /// No answer: a connection error, a timeout, or a request that couldn't
    /// be built.
    Unanswered(VendorFailure),
    /// An answer that isn't a success.
    Answered(reqwest::Response, VendorFailure),
}

impl Failed {
    fn is_transient(&self) -> bool {
        match self {
            Self::Unanswered(failure) | Self::Answered(_, failure) => failure.is_transient(),
        }
    }
}

/// Sends `request`, and again while the vendor fails rather than refuses
/// ([`retry_transient`]). Only for a request that is safe to send twice.
async fn send_retrying(request: reqwest::RequestBuilder) -> Result<reqwest::Response, Failed> {
    let (result, _) = retry_transient(
        || async {
            // Form and JSON bodies are bytes, so these always clone.
            let request = request
                .try_clone()
                .ok_or(Failed::Unanswered(VendorFailure::Final))?;
            let response = request
                .send()
                .await
                .map_err(|error| Failed::Unanswered(vendor::of_transport(&error)))?;
            match vendor::of_response(&response) {
                None => Ok(response),
                Some(failure) => Err(Failed::Answered(response, failure)),
            }
        },
        Failed::is_transient,
    )
    .await;
    result
}

/// What an rmcp registration's failure means. rmcp 3.10 says only in its
/// message: "HTTP request error: ..." when the vendor didn't answer, and
/// "HTTP <status>: <body>" when it answered with a failure.
fn registration_failure(error: &AuthError) -> VendorFailure {
    let AuthError::RegistrationFailed(message) = error else {
        return VendorFailure::Final;
    };
    if message.starts_with("HTTP request error: ") {
        return VendorFailure::Transient;
    }
    message
        .strip_prefix("HTTP ")
        .and_then(|rest| rest.get(..3))
        .and_then(|status| status.parse::<u16>().ok())
        .and_then(VendorFailure::of_status)
        .unwrap_or(VendorFailure::Final)
}

/// A token request to a vendor API's OAuth app endpoint, shaped how it wants.
fn api_token_request(
    request: reqwest::RequestBuilder,
    api: &ApiOAuth,
    client: &Client,
    fields: Vec<(&str, &str)>,
) -> Result<reqwest::RequestBuilder, Error> {
    let secret = client.secret.as_deref().ok_or(Error::OAuth)?;
    let mut fields = fields;
    Ok(match api.token_request {
        ApiTokenRequest::JsonBasic => {
            let body: BTreeMap<_, _> = fields.into_iter().collect();
            request.basic_auth(&client.id, Some(secret)).json(&body)
        }
        ApiTokenRequest::JsonPost => {
            fields.push(("client_id", client.id.as_str()));
            fields.push(("client_secret", secret));
            let body: BTreeMap<_, _> = fields.into_iter().collect();
            request.json(&body)
        }
        ApiTokenRequest::FormPost => {
            fields.push(("client_id", client.id.as_str()));
            fields.push(("client_secret", secret));
            request.form(&fields)
        }
    })
}

/// The app's scopes, or `offline_access` alone when it has none and the
/// authorization server lists it: Netlify issues a refresh token only when
/// asked for it, and rmcp adds it only to a non-empty list.
fn scopes_to_request<'a>(configured: &'a [String], supported: Option<&[String]>) -> Vec<&'a str> {
    if configured.is_empty()
        && supported.is_some_and(|scopes| scopes.iter().any(|scope| scope == OFFLINE_ACCESS))
    {
        return vec![OFFLINE_ACCESS];
    }
    configured.iter().map(String::as_str).collect()
}

/// The client authentication to register with when the server lists its
/// methods and public clients (`none`) aren't among them: Supabase.
fn confidential_auth_method(metadata: &AuthorizationMetadata) -> Option<&'static str> {
    let methods = metadata
        .additional_fields
        .get("token_endpoint_auth_methods_supported")?
        .as_array()?;
    let lists = |name: &str| methods.iter().any(|value| value.as_str() == Some(name));
    if lists("none") {
        None
    } else if lists("client_secret_basic") {
        Some("client_secret_basic")
    } else if lists("client_secret_post") {
        Some("client_secret_post")
    } else {
        None
    }
}

/// Whether a client secret goes in the token request's form rather than in
/// Basic auth. Basic is the default, used whenever the server lists it or lists
/// nothing (GitHub). A server that lists methods without Basic gets the form:
/// those listing `client_secret_post`, and Meta, which lists only `none` yet
/// takes the app secret as a `client_secret` parameter (its manual login flow).
fn secret_post(metadata: &AuthorizationMetadata) -> bool {
    metadata
        .additional_fields
        .get("token_endpoint_auth_methods_supported")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|methods| {
            !methods
                .iter()
                .any(|value| value.as_str() == Some("client_secret_basic"))
        })
}

#[cfg(test)]
mod tests {
    use connect_registry::{ApiOAuth, ApiTokenRequest, ApiTokenResponse};

    use rmcp::transport::auth::AuthorizationMetadata;

    use super::{
        SlackV2Body, TokenBody, TokenError, VendorFailure, refresh_lifetime, refreshed_body,
        refusal_ends_grant, registration_failure, scopes_to_request, secret_post, split_scopes,
    };

    /// rmcp 3.10's messages for a registration that failed: a vendor that
    /// didn't answer or failed is tried again, one that refused is not.
    #[test]
    fn an_rmcp_registration_failure_is_read_from_its_message() {
        use rmcp::transport::auth::AuthError;
        let failed =
            |message: &str| registration_failure(&AuthError::RegistrationFailed(message.into()));
        for message in [
            "HTTP request error: error sending request for url (https://vendor.example/register)",
            "HTTP 503 Service Unavailable: <html>down</html>",
            "HTTP 502 Bad Gateway: ",
            "HTTP 429 Too Many Requests: slow down",
            "HTTP 408 Request Timeout: ",
        ] {
            assert_eq!(failed(message), VendorFailure::Transient, "{message}");
        }
        for message in [
            "HTTP 400 Bad Request: {\"error\":\"invalid_client_metadata\"}",
            "HTTP 403 Forbidden: ",
            "analyze response error: expected value at line 1 column 1",
            "Dynamic client registration not supported",
            "HTTP nonsense",
        ] {
            assert_eq!(failed(message), VendorFailure::Final, "{message}");
        }
        assert_eq!(
            registration_failure(&AuthError::NoAuthorizationSupport),
            VendorFailure::Final
        );
    }

    // Was a bug: HighLevel refused a dead grant's refresh with a 400 whose
    // body named no RFC 6749 error, so the grant stayed active and every
    // token export answered 502, which clients read as Connect being down.
    #[test]
    fn a_refusal_without_an_error_code_ends_the_grant_unless_connects_own_client_was_refused() {
        use connect_registry::ClientRegistration::{Cimd, CustomerApp, Dcr, OwnApp};
        use reqwest::StatusCode;
        let ends = |status: u16, body: Option<serde_json::Value>, kind| {
            let body = body.map(|body| serde_json::from_value::<TokenError>(body).unwrap());
            refusal_ends_grant(StatusCode::from_u16(status).unwrap(), body.as_ref(), kind)
        };
        let unread = || {
            Some(
                serde_json::json!({"error": "UnAuthorized!", "error_description": "Invalid refresh token"}),
            )
        };
        let nest = || Some(serde_json::json!({"statusCode": 400, "message": "Bad Request"}));
        // Refusals in a shape no RFC names: the vendor won't refresh this grant.
        for kind in [Dcr, Cimd, OwnApp, CustomerApp] {
            assert!(ends(400, unread(), kind), "{kind:?}");
            assert!(ends(400, nest(), kind), "{kind:?}");
            assert!(ends(403, Some(serde_json::json!({})), kind), "{kind:?}");
        }
        // A 401 is how a token endpoint refuses the client: Connect's own
        // client refused is Connect's to fix, and no new consent would help.
        assert!(!ends(401, unread(), OwnApp));
        assert!(!ends(401, unread(), Cimd));
        assert!(ends(401, unread(), Dcr));
        assert!(ends(401, unread(), CustomerApp));
        // The RFC's own codes keep their meaning.
        assert!(ends(
            400,
            Some(serde_json::json!({"error": "invalid_grant"})),
            OwnApp
        ));
        assert!(!ends(
            400,
            Some(serde_json::json!({"error": "invalid_scope"})),
            OwnApp
        ));
        assert!(ends(
            400,
            Some(serde_json::json!({"error": "invalid_client"})),
            Dcr
        ));
        assert!(!ends(
            400,
            Some(serde_json::json!({"error": "invalid_client"})),
            OwnApp
        ));
        assert!(!ends(
            400,
            Some(serde_json::json!({"error": "invalid_request"})),
            Dcr
        ));
        assert!(!ends(
            400,
            Some(serde_json::json!({"error": "unsupported_grant_type"})),
            Dcr
        ));
        // So does any other code: a vendor saying to try later, or one only it knows.
        for code in ["temporarily_unavailable", "slow_down", "rate_limited"] {
            assert!(
                !ends(400, Some(serde_json::json!({"error": code})), Dcr),
                "{code}"
            );
        }
        // Not JSON (a proxy's page): nothing says the vendor refused the grant.
        assert!(!ends(400, None, Dcr));
        // Only a client error refuses.
        assert!(!ends(302, unread(), Dcr));
    }

    #[test]
    fn a_refused_refresh_logs_only_the_vendors_code() {
        let code = |body: serde_json::Value| {
            serde_json::from_value::<TokenError>(body)
                .unwrap()
                .code()
                .map(str::to_owned)
        };
        assert_eq!(
            code(
                serde_json::json!({"error": "invalid_grant", "error_description": "Refresh token expired"})
            ),
            Some("invalid_grant".to_owned())
        );
        assert_eq!(
            code(serde_json::json!({"error": "invalid_client"})),
            Some("invalid_client".to_owned())
        );
        assert_eq!(code(serde_json::json!({"message": "nope"})), None);
        assert_eq!(
            code(serde_json::json!({"error": "Bad token ya29.secret"})),
            None
        );
        assert_eq!(code(serde_json::json!({"error": "x".repeat(65)})), None);
    }

    fn metadata(methods: Option<&[&str]>) -> AuthorizationMetadata {
        let mut value = serde_json::json!({
            "authorization_endpoint": "https://vendor.example/authorize",
            "token_endpoint": "https://vendor.example/token",
        });
        if let Some(methods) = methods {
            value["token_endpoint_auth_methods_supported"] = serde_json::json!(methods);
        }
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn a_secret_goes_in_basic_auth_unless_the_server_lists_methods_without_it() {
        assert!(!secret_post(&metadata(None)), "GitHub lists nothing");
        assert!(!secret_post(&metadata(Some(&[
            "client_secret_basic",
            "none"
        ]))));
        assert!(!secret_post(&metadata(Some(&[
            "client_secret_basic",
            "client_secret_post"
        ]))));
        assert!(
            secret_post(&metadata(Some(&["client_secret_post"]))),
            "Slack"
        );
        assert!(secret_post(&metadata(Some(&[
            "none",
            "client_secret_post"
        ]))));
        assert!(secret_post(&metadata(Some(&["none"]))), "Meta");
    }

    fn strings(scopes: &[&str]) -> Vec<String> {
        scopes.iter().map(|scope| (*scope).to_owned()).collect()
    }

    #[test]
    fn no_scopes_asks_for_offline_access_when_the_server_lists_it() {
        let supported = strings(&["offline_access", "read", "write"]);
        assert_eq!(scopes_to_request(&[], Some(&supported)), ["offline_access"]);
    }

    #[test]
    fn no_scopes_stays_empty_when_the_server_does_not_list_it() {
        assert!(scopes_to_request(&[], Some(&strings(&["read"]))).is_empty());
        assert!(scopes_to_request(&[], None).is_empty());
    }

    #[test]
    fn configured_scopes_go_as_they_are() {
        let configured = strings(&["read"]);
        let supported = strings(&["offline_access", "read"]);
        assert_eq!(scopes_to_request(&configured, Some(&supported)), ["read"]);
    }

    #[test]
    fn slacks_user_token_reads_as_a_bearer_with_each_comma_scope() {
        let body: TokenBody = serde_json::from_str(
            r#"{"ok":true,"access_token":"xoxp-1","token_type":"user","scope":"search:read,chat:write"}"#,
        )
        .unwrap();
        let api = ApiOAuth {
            authorization_url: "https://slack.com/oauth/v2_user/authorize".into(),
            token_url: "https://slack.com/api/oauth.v2.user.access".into(),
            scopes: vec![],
            scope_separator: ",".into(),
            scope_param: "scope".into(),
            authorize_params: Default::default(),
            token_request: ApiTokenRequest::FormPost,
            token_response: Default::default(),
            legacy_scopes: Default::default(),
            serves_mcp: true,
            revocation_url: None,
            revocation: connect_registry::Revocation::Token,
            revokes: None,
        };
        let grant = split_scopes(&api, body.into_grant(None, &[], None).unwrap());
        assert_eq!(grant.token_type, "Bearer");
        assert_eq!(grant.scopes, ["search:read", "chat:write"]);
    }

    fn slack_v2() -> ApiOAuth {
        ApiOAuth {
            authorization_url: "https://slack.com/oauth/v2/authorize".into(),
            token_url: "https://slack.com/api/oauth.v2.access".into(),
            scopes: vec!["search:read".into(), "chat:write".into()],
            scope_separator: ",".into(),
            scope_param: "user_scope".into(),
            authorize_params: Default::default(),
            token_request: ApiTokenRequest::FormPost,
            token_response: ApiTokenResponse::SlackV2,
            legacy_scopes: Default::default(),
            serves_mcp: true,
            revocation_url: None,
            revocation: connect_registry::Revocation::Token,
            revokes: None,
        }
    }

    fn exchange(body: serde_json::Value) -> Result<crate::domain::oauth::ApiExchange, ()> {
        let body: SlackV2Body = serde_json::from_value(body).map_err(|_| ())?;
        body.into_exchange(&slack_v2()).map_err(|_| ())
    }

    /// The shape Slack answered a live install with, tokens and ids replaced.
    fn slack_install() -> serde_json::Value {
        serde_json::json!({
            "ok": true,
            "app_id": "A0MOCK",
            "authed_user": {
                "id": "U0MOCKUSER",
                "scope": "search:read,chat:write",
                "access_token": "xoxp-user",
                "token_type": "user"
            },
            "scope": "team:read",
            "token_type": "bot",
            "access_token": "xoxb-bot",
            "bot_user_id": "U0MOCKBOT",
            "team": {"id": "T0MOCKTEAM", "name": "Mock"},
            "enterprise": null,
            "is_enterprise_install": false
        })
    }

    #[test]
    fn slacks_install_is_the_users_grant_and_the_workspaces_bot() {
        let exchanged = exchange(slack_install()).unwrap();
        assert_eq!(exchanged.grant.access_token, "xoxp-user");
        assert_eq!(exchanged.grant.token_type, "Bearer");
        assert_eq!(exchanged.grant.scopes, ["search:read", "chat:write"]);
        assert!(exchanged.grant.refresh_token.is_none());
        let bot = exchanged.slack_install.unwrap();
        assert_eq!(bot.team_id, "T0MOCKTEAM");
        assert_eq!(bot.slack_user_id, "U0MOCKUSER");
        assert_eq!(bot.token.as_str(), "xoxb-bot");
        assert_eq!(exchanged.workspace.as_deref(), Some("T0MOCKTEAM"));
    }

    #[test]
    fn slacks_install_without_a_whole_bot_is_the_grant_alone() {
        for strip in ["token_type", "access_token", "team"] {
            let mut body = slack_install();
            body.as_object_mut().unwrap().remove(strip);
            let exchanged = exchange(body).unwrap();
            assert_eq!(exchanged.grant.access_token, "xoxp-user", "{strip}");
            assert!(exchanged.slack_install.is_none(), "{strip}");
        }
        let mut body = slack_install();
        body["authed_user"].as_object_mut().unwrap().remove("id");
        assert!(exchange(body).unwrap().slack_install.is_none());
        let mut body = slack_install();
        body["token_type"] = "user".into();
        assert!(exchange(body).unwrap().slack_install.is_none());
    }

    #[test]
    fn slacks_install_fails_on_ok_false_or_without_the_users_grant() {
        assert!(exchange(serde_json::json!({"ok": false, "error": "invalid_code"})).is_err());
        let mut refused = slack_install();
        refused["ok"] = false.into();
        assert!(exchange(refused).is_err());
        let mut no_user = slack_install();
        no_user.as_object_mut().unwrap().remove("authed_user");
        assert!(exchange(no_user).is_err());
        let mut no_user_token = slack_install();
        no_user_token["authed_user"]
            .as_object_mut()
            .unwrap()
            .remove("access_token");
        assert!(exchange(no_user_token).is_err());
    }

    #[test]
    fn a_slack_refresh_reads_the_users_grant_never_the_bots() {
        let body = serde_json::to_vec(&slack_install()).unwrap();
        let grant = refreshed_body(&slack_v2(), &body).unwrap();
        assert_eq!(grant.access_token, "xoxp-user");
        let flat = br#"{"ok":true,"access_token":"xoxp-flat","token_type":"user"}"#;
        assert_eq!(
            refreshed_body(&slack_v2(), flat).unwrap().access_token,
            "xoxp-flat"
        );
        // Standard apps read the top level, as before.
        let mut standard = slack_v2();
        standard.token_response = ApiTokenResponse::Standard;
        assert_eq!(
            refreshed_body(&standard, &body).unwrap().access_token,
            "xoxb-bot"
        );
    }

    #[test]
    fn a_refresh_tokens_lifetime_is_read_by_either_name_and_never_breaks_a_grant() {
        let days = |body: &str| refresh_lifetime(body.as_bytes()).map(|ttl| ttl.num_days());
        assert_eq!(days(r#"{"refresh_token_expires_in": 604800}"#), Some(7));
        assert_eq!(days(r#"{"refresh_expires_in": 2592000}"#), Some(30));
        assert_eq!(
            days(r#"{"refresh_expires_in": 5, "refresh_expires_in": 0}"#),
            Some(0)
        );
        assert_eq!(days(r#"{"refresh_token_expires_in": "604800"}"#), None);
        assert_eq!(days(r#"{"expires_in": 3600}"#), None);
        // A repeated or oddly typed lifetime is no reason to refuse the grant.
        let body = br#"{"access_token":"a","refresh_token":"r","token_type":"Bearer","refresh_expires_in":5,"refresh_expires_in":"x"}"#;
        let grant = serde_json::from_slice::<TokenBody>(body)
            .unwrap()
            .into_grant(None, &[], refresh_lifetime(body))
            .unwrap();
        assert_eq!(grant.refresh_by, None);
    }
}
