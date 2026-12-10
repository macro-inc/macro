//! Composio's v3 HTTP API (`/api/v3.1`), through `reqwest` (Composio ships
//! no Rust SDK): auth configs, connect links, connected accounts, the proxy
//! and tool router sessions.
//!
//! Every request carries the project's API key (`x-api-key`) and the trace
//! context. Spans record the app, toolkit, method, status and sizes, never
//! the user (an email, which also rides in Composio's user id), a token, a
//! link or a body; transport errors are recorded without their URL.

use crate::composio::models::{
    AccountStatus, AuthConfig, ComposioApp, ComposioId, ComposioUserId, ConnectLink, ListedAccount,
    ToolSession,
};
use crate::hosted_apps::API_BODY_LIMIT;
use chrono::{DateTime, Utc};
use connectors_core::models::{ApiRequest, ApiResponse, ConnectorId, ConnectorKey};
use connectors_core::ports::SourceRefusal;
use http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use mcp_toolset::{McpServer, client_info};
use rmcp::service::ServiceExt as _;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::{
    StreamableHttpClientTransportConfig, StreamableHttpError,
};
use rootcause::Report;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;
use url::Url;

#[cfg(test)]
mod test;

/// The API version every path is under.
const API_VERSION: &str = "v3.1";
/// The header carrying the project's API key.
pub(crate) const API_KEY_HEADER: &str = "x-api-key";
/// The most accounts one page of a listing asks for.
const LIST_LIMIT: &str = "100";
/// The most pages of accounts read: every connect link leaves an account
/// behind, so a user can hold more than one page.
const ACCOUNT_PAGES: usize = 20;
/// The host (and its subdomains) a tool router session's MCP server may be
/// on for the project's API key to go with it.
const MCP_HOST: &str = "composio.dev";
/// The most auth configs one page asks for.
const AUTH_CONFIG_PAGE: &str = "100";
/// The most pages of auth configs read: a project holds tens.
const AUTH_CONFIG_PAGES: usize = 20;

/// How Macro reaches Composio.
#[derive(Clone)]
pub struct ComposioConfig {
    /// The Composio project's API key.
    pub api_key: String,
    /// Composio's API origin (`service_urls::ComposioApiUrl`).
    pub api_url: Url,
}

impl std::fmt::Debug for ComposioConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ComposioConfig")
            .field("api_key", &"<redacted>")
            .field("api_url", &self.api_url.as_str())
            .finish()
    }
}

/// What a proxied call is for: one connected account to one app. Composio
/// sends a call only to its toolkit's own API host and refuses any other.
#[derive(Clone, Debug)]
pub(crate) struct ProxyTarget {
    /// The app, as the refusal names it.
    pub(crate) app: ConnectorId,
    /// The connected account.
    pub(crate) account: ComposioId,
}

/// Composio refused a tool router session's MCP server (401, 403 or 404):
/// the session ended, so a new one is needed.
#[derive(Debug, thiserror::Error)]
#[error("Composio refused the tool router session")]
pub(crate) struct SessionRefused;

/// Composio's HTTP API.
pub(crate) struct ComposioClient {
    http: reqwest::Client,
    /// MCP sessions: no overall timeout, since their event streams stay open.
    mcp: reqwest::Client,
    config: ComposioConfig,
    environment: &'static str,
}

impl ComposioClient {
    /// A client over `config` for `environment`'s connections.
    pub(crate) fn new(config: ComposioConfig, environment: Environment) -> Result<Self, Report> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(Report::new)?;
        let mcp = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(Report::new)?;
        let environment = match environment {
            Environment::Local => "local",
            Environment::Develop => "dev",
            Environment::Production => "prod",
        };

        Ok(Self {
            http,
            mcp,
            config,
            environment,
        })
    }

    /// The id Composio knows `user` by in this environment.
    pub(crate) fn user_id(&self, user: &MacroUserIdStr<'static>) -> ComposioUserId {
        ComposioUserId::new(self.environment, user)
    }

    /// The headers a tool router session's MCP server at `mcp_url` takes:
    /// the API key. Refused unless `mcp_url` is https on Composio's own
    /// host ([`MCP_HOST`] or a subdomain) or on the configured API host (a
    /// local or test double) over its scheme, so the key never goes
    /// wherever an answer points it, nor in cleartext to Composio.
    pub(crate) fn mcp_headers(&self, mcp_url: &Url) -> Result<HeaderMap, Report> {
        if !self.trusts_mcp_url(mcp_url) {
            return Err(rootcause::report!(
                "Composio named an MCP server off its own host; not sending the API key"
            ));
        }
        let mut value = HeaderValue::from_str(&self.config.api_key)
            .map_err(|_| rootcause::report!("the Composio API key is not a header value"))?;
        value.set_sensitive(true);
        let mut headers = HeaderMap::new();
        headers.insert(HeaderName::from_static(API_KEY_HEADER), value);
        Ok(headers)
    }

    /// Whether `url` is Composio's to receive the API key.
    fn trusts_mcp_url(&self, url: &Url) -> bool {
        let composio = url.scheme() == "https"
            && url.host_str().is_some_and(|host| {
                host == MCP_HOST
                    || host
                        .strip_suffix(MCP_HOST)
                        .is_some_and(|sub| sub.ends_with('.'))
            });
        let configured = &self.config.api_url;
        composio
            || (url.host().is_some()
                && url.host() == configured.host()
                && url.scheme() == configured.scheme())
    }

    /// The API URL at `segments` under `/api/v3.1`, each one escaped.
    fn endpoint(&self, segments: &[&str]) -> Result<Url, Report> {
        let mut url = self.config.api_url.clone();
        url.path_segments_mut()
            .map_err(|()| rootcause::report!("the Composio API URL cannot take a path"))?
            .pop_if_empty()
            .extend(["api", API_VERSION])
            .extend(segments);
        Ok(url)
    }

    /// `builder` with the API key and the trace context.
    fn authed(&self, builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let mut trace = HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut trace);
        builder
            .header(API_KEY_HEADER, &self.config.api_key)
            .headers(trace)
    }

    /// Send `builder`, its transport error stripped of the URL.
    async fn send(
        &self,
        builder: reqwest::RequestBuilder,
        what: &'static str,
    ) -> Result<reqwest::Response, Report> {
        let response = self
            .authed(builder)
            .send()
            .await
            .map_err(|error| rootcause::report!("{what}: {}", error.without_url()))?;
        tracing::Span::current().record("status", response.status().as_u16());
        Ok(response)
    }

    /// The project's enabled auth configs, every page of them up to
    /// [`AUTH_CONFIG_PAGES`]. One whose id or toolkit Composio could not
    /// have issued is skipped.
    #[tracing::instrument(name = "composio.auth_configs", skip_all, fields(status = tracing::field::Empty, pages = tracing::field::Empty, enabled = tracing::field::Empty), err)]
    pub(crate) async fn list_auth_configs(&self) -> Result<Vec<AuthConfig>, Report> {
        let mut configs = Vec::new();
        let mut cursor: Option<String> = None;
        let mut pages = 0;
        loop {
            let mut query = vec![("limit", AUTH_CONFIG_PAGE)];
            if let Some(cursor) = &cursor {
                query.push(("cursor", cursor.as_str()));
            }
            let response = self
                .send(
                    self.http
                        .get(self.endpoint(&["auth_configs"])?)
                        .query(&query),
                    "listing Composio auth configs",
                )
                .await?;
            let page: AuthConfigsWire = success(response).await?;
            pages += 1;
            for config in page.items {
                if !config.status.eq_ignore_ascii_case("ENABLED") {
                    continue;
                }
                match (
                    ComposioId::parse(&config.id),
                    ComposioId::parse(&config.toolkit.slug),
                ) {
                    (Ok(id), Ok(toolkit)) => configs.push(AuthConfig {
                        id,
                        toolkit,
                        logo: https_logo(config.toolkit.logo),
                    }),
                    _ => tracing::warn!("skipping a Composio auth config with a malformed id"),
                }
            }
            cursor = page.next_cursor.filter(|next| !next.is_empty());
            if cursor.is_none() || pages >= AUTH_CONFIG_PAGES {
                break;
            }
        }
        let span = tracing::Span::current();
        span.record("pages", pages);
        span.record("enabled", configs.len());
        Ok(configs)
    }

    /// Composio's hosted connect page on `app`'s auth config for `user`.
    #[tracing::instrument(name = "composio.connect_link", skip_all, fields(app = %app.app, toolkit = app.toolkit.as_str(), status = tracing::field::Empty), err)]
    pub(crate) async fn create_connect_link(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ComposioApp,
    ) -> Result<ConnectLink, Report> {
        let body = serde_json::json!({
            "auth_config_id": app.auth_config_id.as_str(),
            "user_id": self.user_id(user).as_str(),
        });
        let response = self
            .send(
                self.http
                    .post(self.endpoint(&["connected_accounts", "link"])?)
                    .json(&body),
                "creating a Composio connect link",
            )
            .await?;
        let created: ConnectLinkWire = success(response).await?;

        Ok(ConnectLink {
            redirect_url: created.redirect_url,
            expires_at: created.expires_at,
            connected_account_id: created
                .connected_account_id
                .and_then(|id| ComposioId::parse(&id).ok()),
        })
    }

    /// The active accounts Composio holds for `user` under `app`'s auth
    /// config, in no particular order.
    #[tracing::instrument(name = "composio.list_accounts", skip_all, fields(app = %app.app, toolkit = app.toolkit.as_str(), status = tracing::field::Empty, listed = tracing::field::Empty), err)]
    pub(crate) async fn list_accounts(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ComposioApp,
    ) -> Result<Vec<ListedAccount>, Report> {
        let accounts = self
            .accounts(&[
                ("user_ids", self.user_id(user).as_str()),
                ("auth_config_ids", app.auth_config_id.as_str()),
                ("statuses", "ACTIVE"),
            ])
            .await?;

        let accounts: Vec<ListedAccount> = accounts
            .into_iter()
            .filter(|account| {
                account.auth_config_id == app.auth_config_id.as_str()
                    && account.status == AccountStatus::Active
            })
            .collect();
        tracing::Span::current().record("listed", accounts.len());
        Ok(accounts)
    }

    /// The status of every account Composio holds for `user`, by id, every
    /// page of them up to [`ACCOUNT_PAGES`].
    #[tracing::instrument(name = "composio.account_statuses", skip_all, fields(status = tracing::field::Empty, listed = tracing::field::Empty), err)]
    pub(crate) async fn account_statuses(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<HashMap<String, AccountStatus>, Report> {
        let accounts = self
            .accounts(&[("user_ids", self.user_id(user).as_str())])
            .await?;
        tracing::Span::current().record("listed", accounts.len());
        Ok(accounts
            .into_iter()
            .map(|account| (account.id, account.status))
            .collect())
    }

    /// The connected accounts matching `filters`, newest first, every page
    /// of them up to [`ACCOUNT_PAGES`].
    async fn accounts(&self, filters: &[(&str, &str)]) -> Result<Vec<ListedAccount>, Report> {
        let mut accounts = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..ACCOUNT_PAGES {
            let mut query: Vec<(&str, &str)> = filters.to_vec();
            query.extend([
                ("order_by", "created_at"),
                ("order_direction", "desc"),
                ("limit", LIST_LIMIT),
            ]);
            if let Some(cursor) = &cursor {
                query.push(("cursor", cursor.as_str()));
            }
            let response = self
                .send(
                    self.http
                        .get(self.endpoint(&["connected_accounts"])?)
                        .query(&query),
                    "listing Composio connected accounts",
                )
                .await?;
            let listed: AccountsWire = success(response).await?;
            accounts.extend(listed.items.into_iter().map(|account| ListedAccount {
                id: account.id,
                auth_config_id: account.auth_config.id,
                status: account.status,
                created_at: account.created_at,
            }));
            cursor = listed.next_cursor.filter(|next| !next.is_empty());
            if cursor.is_none() {
                return Ok(accounts);
            }
        }
        tracing::warn!(
            pages = ACCOUNT_PAGES,
            "Composio listed more connected accounts than are read"
        );
        Ok(accounts)
    }

    /// One account's status, or `None` when Composio no longer knows it.
    #[tracing::instrument(name = "composio.account_status", skip_all, fields(status = tracing::field::Empty), err)]
    pub(crate) async fn account_status(
        &self,
        account: &ComposioId,
    ) -> Result<Option<AccountStatus>, Report> {
        let response = self
            .send(
                self.http
                    .get(self.endpoint(&["connected_accounts", account.as_str()])?),
                "reading a Composio connected account",
            )
            .await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let read: AccountStatusWire = success(response).await?;
        Ok(Some(read.status))
    }

    /// Delete a connected account at Composio, which drops its credentials.
    /// One Composio no longer knows counts as deleted.
    #[tracing::instrument(name = "composio.delete_account", skip_all, fields(status = tracing::field::Empty), err)]
    pub(crate) async fn delete_account(&self, account: &ComposioId) -> Result<(), Report> {
        let response = self
            .send(
                self.http
                    .delete(self.endpoint(&["connected_accounts", account.as_str()])?),
                "deleting a Composio connected account",
            )
            .await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(());
        }
        failure(response).await
    }

    /// A tool router session whose MCP server serves `toolkit`'s tools
    /// through `account` and nothing else: no meta tools for searching,
    /// connecting accounts or running code.
    #[tracing::instrument(name = "composio.tool_session", skip_all, fields(toolkit = toolkit.as_str(), status = tracing::field::Empty), err)]
    pub(crate) async fn create_tool_session(
        &self,
        user: &MacroUserIdStr<'static>,
        toolkit: &ComposioId,
        account: &ComposioId,
    ) -> Result<ToolSession, Report> {
        let toolkit = toolkit.as_str();
        let body = serde_json::json!({
            "user_id": self.user_id(user).as_str(),
            "toolkits": { "enable": [toolkit] },
            "connected_accounts": { toolkit: [account.as_str()] },
            "manage_connections": { "enable": false },
            "workbench": { "enable": false },
            "search": { "enable": false },
            "execute": { "enable_multi_execute": false },
            "preload": { "tools": "all" },
        });
        let response = self
            .send(
                self.http
                    .post(self.endpoint(&["tool_router", "session"])?)
                    .json(&body),
                "creating a Composio tool router session",
            )
            .await?;
        let created: ToolSessionWire = success(response).await?;

        Ok(ToolSession {
            session_id: created.session_id,
            mcp_url: created.mcp.url,
        })
    }

    /// End a tool router session. Best effort: one already gone, or one
    /// Composio won't end, is left.
    #[tracing::instrument(name = "composio.end_tool_session", skip_all, fields(status = tracing::field::Empty))]
    pub(crate) async fn delete_tool_session(&self, session_id: &str) {
        let ended = match self.endpoint(&["tool_router", "session", session_id]) {
            Ok(url) => self
                .send(
                    self.http.delete(url),
                    "ending a Composio tool router session",
                )
                .await
                .map(drop),
            Err(error) => Err(error),
        };
        if let Err(error) = ended {
            tracing::warn!(error = ?error, "could not end a Composio tool router session");
        }
    }

    /// Open an MCP session on `session`'s server. A 401, 403 or 404 is
    /// [`SessionRefused`]; any other failure is the handshake's.
    #[tracing::instrument(name = "composio.dial", skip_all, err)]
    pub(crate) async fn dial(&self, session: &ToolSession) -> Result<McpServer, Report> {
        let headers = self
            .mcp_headers(&session.mcp_url)?
            .into_iter()
            .filter_map(|(name, value)| Some((name?, value)))
            .collect();
        let config = StreamableHttpClientTransportConfig::with_uri(session.mcp_url.as_str())
            .custom_headers(headers);
        let transport = StreamableHttpClientTransport::with_client(self.mcp.clone(), config);

        client_info().serve(transport).await.map_err(|error| {
            if refused(&error) {
                Report::new(SessionRefused).into_dynamic()
            } else {
                rootcause::report!("the Composio MCP handshake failed: {error}")
            }
        })
    }

    /// Call the app's API through Composio's proxy. A non-2xx answer from the
    /// app is a response, not an error. Composio's own refusal (a 4xx from
    /// the proxy endpoint) is [`SourceRefusal::NeedsReauth`] when the account
    /// is no longer active, and an error otherwise; its 5xx or 429 is an
    /// error without asking about the account. An answer over
    /// [`API_BODY_LIMIT`] is an error, read no further.
    #[tracing::instrument(name = "composio.proxy", skip_all, fields(app = %target.app, method = %request.method, status = tracing::field::Empty, vendor_status = tracing::field::Empty, bytes = tracing::field::Empty), err)]
    pub(crate) async fn proxy(
        &self,
        target: &ProxyTarget,
        request: ApiRequest,
    ) -> Result<ApiResponse, Report> {
        if request.headers.contains_key(header::AUTHORIZATION) {
            return Err(rootcause::report!(
                "Composio's proxy injects Authorization; callers may not set it"
            ));
        }
        let asked = Url::parse(&request.url).map_err(Report::new)?;
        if !sendable(&asked) {
            return Err(Report::new(SourceRefusal::Unsupported(ConnectorKey::App(
                target.app.clone(),
            )))
            .into_dynamic());
        }

        let mut endpoint = asked.clone();
        endpoint.set_query(None);
        endpoint.set_fragment(None);
        let mut parameters: Vec<ParameterWire> = asked
            .query_pairs()
            .map(|(name, value)| ParameterWire {
                name: name.into_owned(),
                value: value.into_owned(),
                kind: ParameterKind::Query,
            })
            .collect();
        for (name, value) in &request.headers {
            let value = value
                .to_str()
                .map_err(|_| rootcause::report!("a header for the app is not text"))?;
            parameters.push(ParameterWire {
                name: name.as_str().to_owned(),
                value: value.to_owned(),
                kind: ParameterKind::Header,
            });
        }
        let body = ProxyWire {
            endpoint: endpoint.as_str(),
            method: request.method.as_str(),
            connected_account_id: target.account.as_str(),
            body: request.body.as_ref(),
            parameters,
        };

        let response = self
            .send(
                self.http
                    .post(self.endpoint(&["tools", "execute", "proxy"])?)
                    .json(&body),
                "calling Composio's proxy",
            )
            .await?;
        if response.status().is_server_error() || response.status() == StatusCode::TOO_MANY_REQUESTS
        {
            return Err(rootcause::report!(
                "Composio answered {}",
                response.status()
            ));
        }
        if !response.status().is_success() {
            let status = response.status();
            return Err(match self.account_status(&target.account).await {
                Ok(Some(AccountStatus::Active)) => {
                    rootcause::report!("Composio answered {status}")
                }
                Ok(_) => Report::new(SourceRefusal::NeedsReauth(ConnectorKey::App(
                    target.app.clone(),
                )))
                .into_dynamic(),
                Err(error) => error,
            });
        }
        let answer: ProxyAnswerWire = serde_json::from_slice(&capped_body(response).await?)
            // A fixed message only: the decoder's can quote the answer.
            .map_err(|_| rootcause::report!("Composio's answer had an unexpected shape"))?;

        let status = StatusCode::from_u16(answer.status)
            .map_err(|_| rootcause::report!("Composio's proxy answered no HTTP status"))?;
        let mut headers = HeaderMap::new();
        for (name, value) in answer.headers {
            if let (Ok(name), Ok(value)) = (
                HeaderName::try_from(name.as_str()),
                HeaderValue::try_from(value.as_str()),
            ) {
                headers.append(name, value);
            }
        }
        let body = match answer.data {
            None | Some(serde_json::Value::Null) => String::new(),
            Some(serde_json::Value::String(text)) => text,
            Some(json) => serde_json::to_string(&json).map_err(Report::new)?,
        };
        let span = tracing::Span::current();
        span.record("vendor_status", status.as_u16());
        span.record("bytes", body.len());

        Ok(ApiResponse {
            status,
            headers,
            body,
        })
    }
}

/// Whether `url` may go to Composio's proxy: https, a host, and no
/// credentials in it. Composio itself refuses a host other than the
/// toolkit's own API, so the grant never reaches a foreign host.
fn sendable(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none()
}

/// Whether an MCP handshake failed because the server refused the session
/// (401, 403 or 404), with or without a challenge.
fn refused(error: &rmcp::service::ClientInitializeError) -> bool {
    let rmcp::service::ClientInitializeError::TransportError { error, .. } = error else {
        return false;
    };
    let Some(error) = error
        .error
        .downcast_ref::<StreamableHttpError<reqwest::Error>>()
    else {
        return false;
    };

    match error {
        StreamableHttpError::AuthRequired(_) | StreamableHttpError::InsufficientScope(_) => true,
        // rmcp reports a refusal without a challenge as `HTTP <status>: ...`.
        StreamableHttpError::UnexpectedServerResponse(message) => {
            message.starts_with("HTTP 401")
                || message.starts_with("HTTP 403")
                || message.starts_with("HTTP 404")
        }
        _ => false,
    }
}

/// A successful answer's JSON. A failure names only its status: Composio's
/// body can quote the request, which carries the user.
async fn success<T: serde::de::DeserializeOwned>(response: reqwest::Response) -> Result<T, Report> {
    let status = response.status();
    if !status.is_success() {
        return Err(rootcause::report!("Composio answered {status}"));
    }
    // A fixed message only: the decoder's can quote tokens.
    response
        .json()
        .await
        .map_err(|_| rootcause::report!("Composio's answer had an unexpected shape"))
}

/// A successful answer's body, up to [`API_BODY_LIMIT`]: one that says or
/// turns out to be longer is an error, read no further.
async fn capped_body(mut response: reqwest::Response) -> Result<Vec<u8>, Report> {
    let over = || rootcause::report!("the app's answer is over {API_BODY_LIMIT} bytes");
    if response
        .content_length()
        .is_some_and(|length| length > API_BODY_LIMIT)
    {
        return Err(over());
    }
    let limit = usize::try_from(API_BODY_LIMIT).unwrap_or(usize::MAX);
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| rootcause::report!("reading Composio's answer: {}", error.without_url()))?
    {
        if body.len().saturating_add(chunk.len()) > limit {
            return Err(over());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// A body-less answer's outcome.
async fn failure(response: reqwest::Response) -> Result<(), Report> {
    let status = response.status();
    if status.is_success() {
        return Ok(());
    }
    Err(rootcause::report!("Composio answered {status}"))
}

// -- wire types ---------------------------------------------------------------

#[derive(Deserialize)]
struct AuthConfigsWire {
    items: Vec<ProjectAuthConfigWire>,
    #[serde(default)]
    next_cursor: Option<String>,
}

/// `logo` when it is an https URL; anything else is no logo.
fn https_logo(logo: Option<String>) -> Option<String> {
    logo.filter(|logo| Url::parse(logo).is_ok_and(|url| url.scheme() == "https"))
}

#[derive(Deserialize)]
struct ProjectAuthConfigWire {
    id: String,
    status: String,
    toolkit: ToolkitWire,
}

#[derive(Deserialize)]
struct ToolkitWire {
    slug: String,
    #[serde(default)]
    logo: Option<String>,
}

#[derive(Deserialize)]
struct ConnectLinkWire {
    redirect_url: Url,
    expires_at: String,
    #[serde(default)]
    connected_account_id: Option<String>,
}

#[derive(Deserialize)]
struct AccountsWire {
    items: Vec<AccountWire>,
    #[serde(default)]
    next_cursor: Option<String>,
}

#[derive(Deserialize)]
struct AccountWire {
    id: String,
    status: AccountStatus,
    auth_config: AuthConfigWire,
    created_at: DateTime<Utc>,
}

#[derive(Deserialize)]
struct AuthConfigWire {
    id: String,
}

#[derive(Deserialize)]
struct AccountStatusWire {
    status: AccountStatus,
}

#[derive(Deserialize)]
struct ToolSessionWire {
    session_id: String,
    mcp: McpWire,
}

#[derive(Deserialize)]
struct McpWire {
    url: Url,
}

#[derive(Serialize)]
struct ProxyWire<'a> {
    endpoint: &'a str,
    method: &'a str,
    connected_account_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<&'a serde_json::Value>,
    parameters: Vec<ParameterWire>,
}

#[derive(Serialize)]
struct ParameterWire {
    name: String,
    value: String,
    #[serde(rename = "type")]
    kind: ParameterKind,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum ParameterKind {
    Header,
    Query,
}

#[derive(Deserialize)]
struct ProxyAnswerWire {
    data: Option<serde_json::Value>,
    status: u16,
    #[serde(default)]
    headers: BTreeMap<String, String>,
}
