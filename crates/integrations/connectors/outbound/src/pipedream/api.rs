use crate::app_directory::ConnectorDirectory;
use crate::pipedream::models::{
    CatalogEntry, CatalogPage, ConnectToken, MacroUserIdStr, PipedreamAccount, PipedreamConnection,
};
use anyhow::Context;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use connectors_core::models::ApiBytesResponse;
use connectors_core::models::{ApiRequest, ApiResponse};
use mcp_toolset::{McpServer, client_info};
use reqwest::header::{HeaderMap, HeaderValue};
use rmcp::service::ServiceExt;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use serde::Deserialize;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use upstream_error::{UpstreamError, UpstreamFailure};
use url::Url;

mod capabilities;
#[cfg(test)]
mod test;

/// Default base URL of the Pipedream REST API.
pub const DEFAULT_API_URL: &str = "https://api.pipedream.com";

/// Default URL of Pipedream's hosted remote MCP server.
pub const DEFAULT_MCP_URL: &str = "https://remote.mcp.pipedream.net";

/// Safety margin subtracted from an access token's lifetime, so we never
/// present a token about to expire mid-request.
const TOKEN_EXPIRY_MARGIN: Duration = Duration::from_secs(60);

/// How an outage of Pipedream is named to users, who never see Pipedream
/// itself: it starts "… is temporarily unavailable. Try again in a few
/// minutes."
pub(crate) const UPSTREAM_SERVICE: &str = "The app connection service";

/// The most accounts one listing asks for; a user holds one per app unless a
/// connect flow went unreported.
const ACCOUNTS_PAGE_LIMIT: &str = "100";

/// Configuration for [`PipedreamClient`].
#[derive(Clone, Debug)]
pub struct PipedreamConfig {
    /// OAuth client ID for the Pipedream API (project settings → API keys).
    pub client_id: String,
    /// OAuth client secret for the Pipedream API.
    pub client_secret: String,
    /// The Pipedream Connect project ID (`proj_...`).
    pub project_id: String,
    /// The Pipedream project environment: `development` or `production`.
    pub environment: String,
    /// Origins allowed to use Connect tokens from the browser (the app
    /// origins that embed the hosted Connect UI). Pipedream refuses to be
    /// framed by origins outside this list; localhost is only tolerated by
    /// default in the `development` project environment.
    pub allowed_origins: Vec<String>,
    /// Base URL of the Pipedream API. [`DEFAULT_API_URL`] unless overridden.
    pub api_url: String,
    /// URL of Pipedream's remote MCP server. [`DEFAULT_MCP_URL`] unless
    /// overridden.
    pub mcp_url: String,
}

/// HTTP adapter for Pipedream Connect and Pipedream's remote MCP server.
///
/// Implements [`PipedreamConnect`] (Connect tokens + account lifecycle),
/// [`ConnectorDirectory`] (the app directory backing the catalog), and
/// [`McpConnection`] (per-user, per-app MCP sessions). API access tokens are
/// obtained via the OAuth client-credentials grant and cached until shortly
/// before expiry.
pub struct PipedreamClient {
    http: reqwest::Client,
    config: PipedreamConfig,
    /// Absolute URL Pipedream posts connect-flow outcomes to, minted into
    /// every Connect token. Unset when the host did not configure a webhook.
    webhook_uri: Option<String>,
    access_token: Mutex<Option<CachedToken>>,
}

#[derive(Clone)]
struct CachedToken {
    token: String,
    valid_until: Instant,
}

impl PipedreamClient {
    /// Build a client from config. Fails only if the underlying HTTP client
    /// can't be constructed.
    pub fn new(config: PipedreamConfig) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .context("building Pipedream HTTP client")?;
        Ok(Self {
            http,
            config,
            webhook_uri: None,
            access_token: Mutex::new(None),
        })
    }

    /// Mint connect tokens with this webhook so Pipedream reports in-UI
    /// connect-flow outcomes. Hosts that never mint tokens can skip this.
    pub fn with_webhook_uri(mut self, webhook_uri: impl Into<String>) -> Self {
        self.webhook_uri = Some(webhook_uri.into());
        self
    }

    fn api(&self, path: &str) -> String {
        format!("{}/v1{path}", self.config.api_url.trim_end_matches('/'))
    }

    fn connect_api(&self, path: &str) -> String {
        self.api(&format!("/connect/{}{path}", self.config.project_id))
    }

    /// A valid API access token, fetched via the client-credentials grant
    /// and cached until shortly before expiry.
    async fn access_token(&self) -> anyhow::Result<String> {
        if let Some(cached) = self.access_token.lock().unwrap().as_ref()
            && cached.valid_until > Instant::now()
        {
            return Ok(cached.token.clone());
        }
        tracing::debug!("pipedream api token absent or near expiry; requesting a fresh one");

        let response = self
            .http
            .post(self.api("/oauth/token"))
            .form(&[
                ("grant_type", "client_credentials"),
                ("client_id", self.config.client_id.as_str()),
                ("client_secret", self.config.client_secret.as_str()),
            ])
            .send()
            .await
            .map_err(unanswered)
            .context("requesting Pipedream access token")?;
        let response = error_for_status(response).await?;

        // A fixed diagnostic only: the decoder's message can quote the
        // response, which carries the token.
        let token: TokenResponse = response
            .json()
            .await
            .map_err(|_| anyhow::anyhow!("Pipedream's token response had an unexpected shape"))?;

        let ttl = Duration::from_secs(token.expires_in.unwrap_or(3600))
            .saturating_sub(TOKEN_EXPIRY_MARGIN);
        *self.access_token.lock().unwrap() = Some(CachedToken {
            token: token.access_token.clone(),
            valid_until: Instant::now() + ttl,
        });

        Ok(token.access_token)
    }

    async fn authed(
        &self,
        req: reqwest::RequestBuilder,
    ) -> anyhow::Result<reqwest::RequestBuilder> {
        Ok(req
            .bearer_auth(self.access_token().await?)
            .header("X-PD-Environment", &self.config.environment))
    }
}

impl PipedreamClient {
    /// A short-lived token that opens Pipedream's hosted connect dialog for
    /// `external_user_id` (our user id).
    #[tracing::instrument(skip(self), err)]
    pub(crate) async fn create_connect_token(
        &self,
        external_user_id: &str,
    ) -> anyhow::Result<ConnectToken> {
        let mut body = serde_json::json!({
            "external_user_id": external_user_id,
            "external_id": external_user_id,
        });
        if !self.config.allowed_origins.is_empty() {
            body["allowed_origins"] = serde_json::json!(self.config.allowed_origins);
        }
        if let Some(webhook_uri) = &self.webhook_uri {
            body["webhook_uri"] = serde_json::json!(webhook_uri);
        }

        let response = self
            .authed(self.http.post(self.connect_api("/tokens")))
            .await?
            .json(&body)
            .send()
            .await
            .map_err(unanswered)
            .context("creating Pipedream connect token")?;
        let response = error_for_status(response).await?;

        let token: ConnectTokenResponse = response
            .json()
            .await
            .context("decoding Pipedream connect token response")?;

        Ok(ConnectToken {
            token: token.token,
            expires_at: token.expires_at,
            connect_link_url: token.connect_link_url,
        })
    }

    /// The accounts connected for `external_user_id` (our user id) to
    /// `app_slug`, in no particular order.
    #[tracing::instrument(skip(self, external_user_id), err)]
    pub(crate) async fn list_accounts(
        &self,
        external_user_id: &str,
        app_slug: &str,
    ) -> anyhow::Result<Vec<PipedreamAccount>> {
        let response = self
            .authed(self.http.get(self.connect_api("/accounts")).query(&[
                ("external_user_id", external_user_id),
                ("app", app_slug),
                ("limit", ACCOUNTS_PAGE_LIMIT),
            ]))
            .await?
            .send()
            .await
            .map_err(unanswered)
            .context("listing Pipedream accounts")?;
        let response = error_for_status(response).await?;

        let accounts: AccountsResponse = response
            .json()
            .await
            .context("decoding Pipedream accounts response")?;
        Ok(accounts.data.into_iter().map(Into::into).collect())
    }

    /// Delete a connected account from Pipedream, revoking the grant. An
    /// account Pipedream no longer knows counts as deleted.
    #[tracing::instrument(skip(self), err)]
    pub(crate) async fn delete_account(&self, account_id: &str) -> anyhow::Result<()> {
        let response = self
            .authed(
                self.http
                    .delete(self.connect_api(&format!("/accounts/{account_id}"))),
            )
            .await?
            .send()
            .await
            .map_err(unanswered)
            .context("deleting Pipedream account")?;

        if response.status() == reqwest::StatusCode::NOT_FOUND {
            // Already gone remotely — nothing left to revoke.
            return Ok(());
        }
        error_for_status(response).await?;
        Ok(())
    }
}

impl PipedreamClient {
    /// Pipedream's connectable app under `app_slug`, whoever asks.
    #[tracing::instrument(skip(self), err, fields(app = %app_slug))]
    pub(crate) async fn retrieve_app(
        &self,
        app_slug: &str,
    ) -> anyhow::Result<Option<CatalogEntry>> {
        // The slug is interpolated into the path. Anything outside Pipedream's
        // app-slug charset is not an app, and is not requested.
        if !is_app_slug(app_slug) {
            return Ok(None);
        }

        let response = self
            .authed(
                self.http
                    .get(self.api(&format!("/connect/apps/{app_slug}"))),
            )
            .await?
            .send()
            .await
            .map_err(unanswered)
            .context("retrieving Pipedream app")?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let response = error_for_status(response).await?;

        let body: serde_json::Value = response
            .json()
            .await
            .context("decoding Pipedream app response")?;
        let app = body.get("data").unwrap_or(&body).clone();
        let app: AppResponse = serde_json::from_value(app).context("parsing Pipedream app")?;
        Ok(connectable_catalog_entry(app_slug, app))
    }
}

impl ConnectorDirectory for PipedreamClient {
    async fn retrieve(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        app_slug: &str,
    ) -> anyhow::Result<Option<CatalogEntry>> {
        self.retrieve_app(app_slug).await
    }

    #[tracing::instrument(skip(self), err)]
    async fn search(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        search: Option<&str>,
        cursor: Option<&str>,
        limit: u32,
    ) -> anyhow::Result<CatalogPage> {
        let mut query: Vec<(&str, String)> = vec![
            ("limit", limit.to_string()),
            // `featured_weight` is Pipedream's popularity ordering (the sort
            // behind pipedream.com/apps); without it the directory comes back
            // in an order nobody would browse.
            ("sort_key", "featured_weight".to_owned()),
            ("sort_direction", "desc".to_owned()),
            // Apps without actions expose no MCP tools, so there is nothing
            // to connect them for.
            ("has_actions", "true".to_owned()),
        ];
        if let Some(search) = search {
            query.push(("q", search.to_owned()));
        }
        if let Some(cursor) = cursor {
            query.push(("after", cursor.to_owned()));
        }

        let response = self
            .authed(self.http.get(self.api("/connect/apps")))
            .await?
            .query(&query)
            .send()
            .await
            .map_err(unanswered)
            .context("querying Pipedream app directory")?;
        let response = error_for_status(response).await?;

        let body: AppsResponse = response
            .json()
            .await
            .context("decoding Pipedream apps response")?;

        // The page is exhausted when it comes back short; `end_cursor` alone
        // can't tell us, since it's present on the last page too.
        let next_cursor = if body.data.len() < limit as usize {
            None
        } else {
            body.page_info.and_then(|p| p.end_cursor)
        };

        let entries = body
            .data
            .into_iter()
            .filter_map(offered_catalog_entry)
            .collect();

        Ok(CatalogPage {
            entries,
            next_cursor,
        })
    }
}

/// How to address Pipedream's remote MCP server on behalf of one user's
/// connected app.
///
/// The bearer is our project-level API token and the headers are what scope a
/// request to the user and app - Pipedream injects the account's own
/// credentials server-side from nothing but these. That is why this exists as
/// a value handed to a proxy rather than only inside a client: whoever holds
/// the bearer can claim to be any user, so the caller is expected to keep it
/// away from anything user-controlled.
///
/// An outbound vocabulary, not a domain one, typed accordingly: headers are a
/// validated `HeaderMap` and the destination a parsed `Url`, so an injectable
/// value fails here, where it originates, and consumers have nothing left to
/// re-validate.
#[derive(Clone, Debug)]
pub(crate) struct McpUpstreamCall {
    /// URL of Pipedream's remote MCP server.
    pub url: Url,
    /// Our project API token, for `Authorization: Bearer`.
    pub bearer_token: String,
    /// The `x-pd-*` headers scoping the call to the record's user and app.
    pub headers: HeaderMap,
}

impl PipedreamClient {
    /// The upstream call scoped to `record`'s app for `record.user_id`, for
    /// callers that proxy raw MCP-over-HTTP traffic. It carries our
    /// project-level bearer, so it must never travel anywhere
    /// user-controlled.
    #[tracing::instrument(skip_all, err, fields(app = %record.app_slug))]
    pub(crate) async fn mcp_upstream(
        &self,
        record: &PipedreamConnection,
    ) -> anyhow::Result<McpUpstreamCall> {
        let mut headers = HeaderMap::new();
        let header = |value: &str| {
            HeaderValue::from_str(value).with_context(|| format!("{value:?} is not a header value"))
        };
        headers.insert("x-pd-project-id", header(&self.config.project_id)?);
        headers.insert("x-pd-environment", header(&self.config.environment)?);
        headers.insert("x-pd-external-user-id", header(record.user_id.as_ref())?);
        headers.insert("x-pd-app-slug", header(&record.app_slug)?);
        // Flat per-app tools; no configuration meta-tools.
        headers.insert("x-pd-tool-mode", HeaderValue::from_static("tools-only"));

        Ok(McpUpstreamCall {
            url: Url::parse(&self.config.mcp_url).context("PIPEDREAM_MCP_URL is not a url")?,
            bearer_token: self.access_token().await?,
            headers,
        })
    }

    /// Open an MCP session on Pipedream's remote server, scoped to
    /// `record`'s app for `record.user_id`; Pipedream injects the account's
    /// credentials server-side, so no tokens pass through here.
    #[tracing::instrument(skip_all, err, fields(app = %record.app_slug, user_id = %record.user_id))]
    pub(crate) async fn dial_mcp(&self, record: &PipedreamConnection) -> anyhow::Result<McpServer> {
        let upstream = self.mcp_upstream(record).await?;

        let mut headers = upstream.headers;
        let mut auth = HeaderValue::from_str(&format!("Bearer {}", upstream.bearer_token))
            .map_err(|e| anyhow::anyhow!("invalid bearer token: {e}"))?;
        auth.set_sensitive(true);
        headers.insert(reqwest::header::AUTHORIZATION, auth);

        let client = reqwest::Client::builder()
            .default_headers(headers)
            .build()
            .context("building Pipedream MCP HTTP client")?;

        let config = StreamableHttpClientTransportConfig::with_uri(upstream.url.as_str());
        let transport = StreamableHttpClientTransport::with_client(client, config);
        Ok(client_info().serve(transport).await?)
    }
}

/// The prefix Pipedream's Connect proxy strips to find upstream headers.
const PROXY_HEADER_PREFIX: &str = "x-pd-proxy-";

impl PipedreamClient {
    /// Call `connection`'s app API with the account's credentials, which
    /// Pipedream injects server-side. A non-2xx answer from the app is a
    /// response, not an error, so callers can read its status and back off.
    /// Never log the body: some apps return secrets. Never record the user:
    /// their id is an email, and it rides in the proxy URL's query, so a
    /// transport error is recorded without its URL.
    #[tracing::instrument(skip_all, err, fields(app = %connection.app_slug, method = ?request.method))]
    pub(crate) async fn proxy(
        &self,
        connection: &PipedreamConnection,
        request: ApiRequest,
    ) -> anyhow::Result<ApiResponse> {
        let response = self.send_proxied(connection, request).await?;
        let status = response.status();
        let headers = response.headers().clone();
        let body = response
            .text()
            .await
            .map_err(reqwest::Error::without_url)
            .context("reading the Pipedream Connect proxy response")?;
        Ok(ApiResponse {
            status,
            headers,
            body,
        })
    }

    /// [`proxy`](Self::proxy), keeping the app's body byte for byte (file
    /// downloads and binary exports). Reads the body as it arrives and stops
    /// once it is longer than `limit`, so an oversized file is never held.
    #[tracing::instrument(skip_all, err, fields(app = %connection.app_slug, method = ?request.method, bytes = tracing::field::Empty, over_limit = tracing::field::Empty))]
    pub(crate) async fn proxy_bytes(
        &self,
        connection: &PipedreamConnection,
        request: ApiRequest,
        limit: u64,
    ) -> anyhow::Result<ApiBytesResponse> {
        let mut response = self.send_proxied(connection, request).await?;
        let status = response.status();
        let headers = response.headers().clone();
        let mut body = Vec::new();
        let mut over_limit = response
            .content_length()
            .is_some_and(|length| length > limit);
        while !over_limit
            && let Some(chunk) = response
                .chunk()
                .await
                .map_err(reqwest::Error::without_url)
                .context("reading the Pipedream Connect proxy response")?
        {
            if (body.len() + chunk.len()) as u64 > limit {
                over_limit = true;
            } else {
                body.extend_from_slice(&chunk);
            }
        }
        if over_limit {
            body = Vec::new();
        }
        let span = tracing::Span::current();
        span.record("bytes", body.len());
        span.record("over_limit", over_limit);
        Ok(ApiBytesResponse {
            status,
            headers,
            body,
            over_limit,
        })
    }

    async fn send_proxied(
        &self,
        connection: &PipedreamConnection,
        request: ApiRequest,
    ) -> anyhow::Result<reqwest::Response> {
        let ApiRequest {
            method,
            url,
            headers,
            body,
        } = request;
        if headers.contains_key(http::header::AUTHORIZATION) {
            anyhow::bail!("the Connect proxy injects Authorization; callers may not set it");
        }
        let endpoint = self.connect_api(&format!("/proxy/{}", URL_SAFE_NO_PAD.encode(&url)));
        let mut request = self
            .authed(self.http.request(method, endpoint))
            .await?
            .query(&[
                ("external_user_id", connection.user_id.as_ref()),
                ("account_id", connection.account_id.as_str()),
            ]);
        for (name, value) in &headers {
            request = request.header(format!("{PROXY_HEADER_PREFIX}{name}"), value);
        }
        if let Some(body) = &body {
            request = request.json(body);
        }

        request
            .send()
            .await
            .map_err(unanswered)
            .context("calling the Pipedream Connect proxy")
    }
}

/// The charset a Pipedream app slug may use. A segment outside it could never
/// name an app, and must not be placed in a request path.
fn is_app_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_')
}

/// Apps the catalog never offers. `linkedin` can only post and look up
/// profiles by ID, not search people or read a feed as users expect.
const HIDDEN_APP_SLUGS: &[&str] = &["linkedin"];

/// The app the catalog would offer under `requested_slug`, if that is the app.
fn connectable_catalog_entry(requested_slug: &str, app: AppResponse) -> Option<CatalogEntry> {
    if app.name_slug != requested_slug {
        return None;
    }
    offered_catalog_entry(app)
}

/// An app the catalog offers to connect: one with an auth flow that isn't
/// hidden. Apps with `auth_type: none` have nothing to connect.
fn offered_catalog_entry(app: AppResponse) -> Option<CatalogEntry> {
    if app.auth_type.as_deref() == Some("none")
        || HIDDEN_APP_SLUGS.contains(&app.name_slug.as_str())
    {
        return None;
    }
    Some(CatalogEntry {
        categories: app.categories,
        app_slug: app.name_slug,
        display_name: app.name,
        description: app
            .description
            .filter(|description| !description.is_empty()),
        icon_url: Some(app.img_src).filter(|url| url.starts_with("https://")),
    })
}

/// A non-2xx Pipedream answer as an error naming only its status, under an
/// [`UpstreamError`] when it is Pipedream's failure (a 5xx or 429), so the
/// service answers it as an outage. The body is never kept: it can quote the
/// request, a user or an app's answer, and these errors are recorded on
/// spans.
async fn error_for_status(response: reqwest::Response) -> anyhow::Result<reqwest::Response> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let failed = format!("Pipedream API returned {status}");
    // The status stays on top, as spans record it; the outage sits under it,
    // where `downcast_ref` still finds it.
    Err(
        match UpstreamFailure::from_status(status, response.headers()) {
            Some(failure) => anyhow::Error::new(upstream(failure)).context(failed),
            None => anyhow::Error::msg(failed),
        },
    )
}

/// A request to Pipedream that failed in flight: one that got no answer
/// (unreachable, timed out, cut off) is an outage; one we could not build is
/// our bug and stays plain. The URL is dropped: the proxy's carries the user.
fn unanswered(error: reqwest::Error) -> anyhow::Error {
    let outage = error.is_connect() || error.is_timeout() || error.is_request() || error.is_body();
    let error = anyhow::Error::new(error.without_url());
    if outage {
        error.context(upstream(UpstreamFailure::Unavailable))
    } else {
        error
    }
}

fn upstream(failure: UpstreamFailure) -> UpstreamError {
    UpstreamError {
        service: UPSTREAM_SERVICE,
        failure,
    }
}

// -- wire types ---------------------------------------------------------------

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: Option<u64>,
}

#[derive(Deserialize)]
struct ConnectTokenResponse {
    token: String,
    expires_at: String,
    connect_link_url: String,
}

#[derive(Deserialize)]
struct AccountResponse {
    id: String,
    external_id: Option<String>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    app: AccountApp,
}

impl From<AccountResponse> for PipedreamAccount {
    fn from(account: AccountResponse) -> Self {
        Self {
            id: account.id,
            external_user_id: account.external_id,
            app_slug: account.app.name_slug,
            app_name: account.app.name,
            created_at: account.created_at,
        }
    }
}

#[derive(Deserialize)]
struct AccountsResponse {
    data: Vec<AccountResponse>,
}

#[derive(Deserialize)]
struct AccountApp {
    name_slug: String,
    name: String,
}

#[derive(Deserialize)]
struct AppsResponse {
    data: Vec<AppResponse>,
    page_info: Option<PageInfo>,
}

#[derive(Deserialize)]
struct PageInfo {
    end_cursor: Option<String>,
}

#[derive(Deserialize)]
struct AppResponse {
    name_slug: String,
    name: String,
    // Nullable in the API, not just omissible.
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    auth_type: Option<String>,
    #[serde(default)]
    img_src: String,
    #[serde(default)]
    categories: Vec<String>,
}
