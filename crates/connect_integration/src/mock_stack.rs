//! Drives a deployed Connect binary and its mock vendors through real HTTP.
//! Each scenario gets a new Connect user; one app's mock clock and faults are
//! driven sequentially, while independent apps run in parallel.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    process::ExitCode,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use connect_client::{ConnectClient, wire::ConnectionStatus};
use connect_registry::{App, all_apps};
use connect_vendor_mock::manifest::{
    Advance, ArmFault, CUSTOMER_CLIENT_ID, CUSTOMER_CLIENT_SECRET, ConsentRequest, Redirect,
};
use connect_vendor_mock::profile::Refresh;
use connect_vendor_mock::{Fault, Manifest, Profile, Recorded, load_profile, profiles_dir};
use reqwest::{Client, StatusCode, header};
use serde_json::{Value, json};
use tokio::task::JoinSet;
use url::Url;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::live::{self, AppReport, Outcome, Report};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scenario {
    Connect,
    Export,
    Mcp,
    Refresh,
    DeadRefresh,
    OtherClient,
    VendorDown,
    Revoked,
}

impl Scenario {
    fn name(self) -> &'static str {
        match self {
            Self::Connect => "connect",
            Self::Export => "export",
            Self::Mcp => "mcp",
            Self::Refresh => "refresh",
            Self::DeadRefresh => "dead_refresh",
            Self::OtherClient => "other_client",
            Self::VendorDown => "vendor_down",
            Self::Revoked => "revoked",
        }
    }
}

fn scenarios(profile: &Profile, app: &App) -> Vec<Scenario> {
    let mut selected = vec![Scenario::Connect, Scenario::Export, Scenario::Mcp];
    if profile.token.refresh != Refresh::None
        && profile.token.access_token_lifetime_seconds.is_some()
    {
        selected.extend([Scenario::Refresh, Scenario::DeadRefresh]);
        // Only a fixed client can be swapped out from under its grants.
        if app.customer_app
            || app.client_registration == connect_registry::ClientRegistration::OwnApp
            || app.tenant.as_ref().and_then(|tenant| tenant.byo).is_some()
        {
            selected.push(Scenario::OtherClient);
        }
        selected.push(Scenario::VendorDown);
    }
    selected.push(Scenario::Revoked);
    selected
}

struct Context {
    app: App,
    mock: connect_vendor_mock::manifest::MockedApp,
    profile: Profile,
    base: Url,
    redirect: Url,
    key: Zeroizing<String>,
    http: Client,
}

impl Context {
    fn client(&self) -> Result<ConnectClient, String> {
        ConnectClient::new(self.base.as_str(), self.key.as_str())
            .map_err(|_| "client setup failed".into())
    }

    fn control(&self, route: &str) -> String {
        format!("{}/{route}", self.mock.control)
    }

    async fn recorded(&self) -> Result<Recorded, String> {
        let response = self
            .http
            .get(self.control("recorded"))
            .send()
            .await
            .map_err(|_| "recorded: request failed")?;
        if response.status() != StatusCode::OK {
            return Err(format!("recorded: HTTP {}", response.status()));
        }
        response
            .json()
            .await
            .map_err(|_| "recorded: invalid response".into())
    }

    async fn advance(&self) -> Result<(), String> {
        let seconds = self
            .profile
            .token
            .access_token_lifetime_seconds
            .ok_or("no token lifetime")?
            .saturating_add(1);
        let response = self
            .http
            .post(self.control("advance"))
            .json(&Advance { seconds })
            .send()
            .await
            .map_err(|_| "advance: request failed")?;
        (response.status() == StatusCode::NO_CONTENT)
            .then_some(())
            .ok_or_else(|| format!("advance: HTTP {}", response.status()))
    }

    async fn fault(&self, fault: Fault, times: u32) -> Result<(), String> {
        let response = self
            .http
            .post(self.control("fault"))
            .json(&ArmFault { fault, times })
            .send()
            .await
            .map_err(|_| "fault: request failed")?;
        (response.status() == StatusCode::NO_CONTENT)
            .then_some(())
            .ok_or_else(|| format!("fault: HTTP {}", response.status()))
    }

    async fn status(&self, user: &str, expected: ConnectionStatus) -> Result<(), String> {
        let connection = self
            .client()?
            .connections(user)
            .await
            .map_err(|_| "connections: request failed")?
            .into_iter()
            .find(|entry| entry.app_id == self.app.id.as_str())
            .ok_or("connection missing")?;
        let matches = matches!(
            (connection.status, expected),
            (ConnectionStatus::Active, ConnectionStatus::Active)
                | (ConnectionStatus::NeedsReauth, ConnectionStatus::NeedsReauth)
        );
        matches
            .then_some(())
            .ok_or_else(|| format!("connection status: expected {expected}"))
    }

    async fn connect(&self, user: &str) -> Result<(), String> {
        let redirect_url = self
            .redirect
            .join("done")
            .map_err(|_| "redirect URL invalid")?;
        let session = self
            .client()?
            .create_connect_session(user, self.app.id.as_str(), redirect_url.as_str())
            .await
            .map_err(|_| "connect session: request failed")?;
        let connect_url = Url::parse(&session.connect_url).map_err(|_| "connect URL invalid")?;
        if connect_url.origin() != self.base.origin()
            || !connect_url.path().starts_with("/v1/connect/")
        {
            return Err("connect URL points outside Connect".into());
        }
        let response = self
            .http
            .get(connect_url.clone())
            .send()
            .await
            .map_err(|_| "connect page: request failed")?;
        let mut page = Answer::read(response).await?;
        if self.app.customer_app
            || self.app.tenant.is_some()
            || self
                .app
                .org_setup
                .as_ref()
                .is_some_and(|setup| setup.required)
        {
            if page.status != StatusCode::OK {
                return Err(format!("connect page: HTTP {}", page.status));
            }
            let page_response = if self.app.customer_app {
                self.http
                    .post(connect_url.clone())
                    .form(&[
                        ("client_id", CUSTOMER_CLIENT_ID),
                        ("client_secret", CUSTOMER_CLIENT_SECRET),
                    ])
                    .send()
                    .await
            } else if self.app.tenant.is_some() {
                self.http
                    .post(connect_url.clone())
                    .form(&[("tenant", "mock-tenant")])
                    .send()
                    .await
            } else {
                self.http
                    .get(format!("{connect_url}?proceed=1"))
                    .send()
                    .await
            }
            .map_err(|_| "setup page: request failed")?;
            let mut page_answer = Answer::read(page_response).await?;
            if self
                .app
                .tenant
                .as_ref()
                .and_then(|tenant| tenant.byo)
                .is_some()
                && page_answer.status == StatusCode::OK
                && page_answer.onward.is_none()
            {
                let connection_url = format!(
                    "{}/{}",
                    self.mock.mcp_url,
                    self.profile
                        .discovery
                        .connection_id
                        .as_deref()
                        .ok_or("connection id missing")?
                );
                let response = self
                    .http
                    .post(connect_url.clone())
                    .form(&[
                        ("connection_url", connection_url.as_str()),
                        ("client_id", CUSTOMER_CLIENT_ID),
                        ("client_secret", CUSTOMER_CLIENT_SECRET),
                    ])
                    .send()
                    .await
                    .map_err(|_| "connection setup: request failed")?;
                page_answer = Answer::read(response).await?;
            }
            // A site picked from a list is followed by its admin's steps.
            if self
                .app
                .tenant
                .as_ref()
                .is_some_and(|tenant| !tenant.choices.is_empty())
                && self
                    .app
                    .org_setup
                    .as_ref()
                    .is_some_and(|setup| setup.required)
            {
                if page_answer.status != StatusCode::OK {
                    return Err(format!("org setup page: HTTP {}", page_answer.status));
                }
                let response = self
                    .http
                    .get(format!("{connect_url}?proceed=1"))
                    .send()
                    .await
                    .map_err(|_| "org setup page: request failed")?;
                page_answer = Answer::read(response).await?;
            }
            page = page_answer;
        }
        // A key-only API's key comes before org setup and the vendor's
        // consent: the mock's own key, which its check read takes.
        if let Some(api_key) = &self.mock.api_key {
            if page.status != StatusCode::OK || !page.asks_for_api_key {
                return Err(format!("API key page: HTTP {}", page.status));
            }
            let response = self
                .http
                .post(connect_url.clone())
                .form(&[("api_key", api_key.as_str())])
                .send()
                .await
                .map_err(|_| "API key page: request failed")?;
            page = Answer::read(response).await?;
        }
        let authorization = page.authorization()?;
        if !starts_at(&authorization, &self.mock.authorization_url) {
            return Err("authorization redirect targets wrong endpoint".into());
        }
        let consent = self
            .http
            .post(self.control("consent"))
            .json(&ConsentRequest {
                authorization_url: authorization.to_string(),
                grant: None,
                user: None,
            })
            .send()
            .await
            .map_err(|_| "consent: request failed")?;
        if consent.status() != StatusCode::OK {
            return Err(format!("consent: HTTP {}", consent.status()));
        }
        let redirect: Redirect = consent
            .json()
            .await
            .map_err(|_| "consent: invalid response")?;
        let callback = Url::parse(&redirect.redirect).map_err(|_| "callback URL invalid")?;
        let expected_callback = self
            .base
            .join("v1/oauth/callback")
            .map_err(|_| "base URL invalid")?;
        // A customer's own DCR client at an app that isolates customers
        // comes back to its own callback, one segment below the shared one.
        let own_callback = callback
            .path()
            .strip_prefix(expected_callback.path())
            .and_then(|rest| rest.strip_prefix('/'))
            .is_some_and(|partition| !partition.is_empty() && !partition.contains('/'));
        if callback.origin() != expected_callback.origin()
            || (callback.path() != expected_callback.path() && !own_callback)
        {
            return Err("consent redirect targets wrong callback".into());
        }
        let answer = self
            .http
            .get(callback)
            .send()
            .await
            .map_err(|_| "callback: request failed")?;
        let landed = location(&answer, StatusCode::SEE_OTHER, "callback")?;
        if !starts_at(&landed, redirect_url.as_str())
            || query(&landed, "status") != Some("connected".into())
        {
            return Err("callback did not return connected".into());
        }
        self.status(user, ConnectionStatus::Active).await
    }

    /// The token export; whether the MCP grant's token expires.
    async fn export(&self, user: &str) -> Result<bool, String> {
        let token = self
            .client()?
            .access_token(user, self.app.id.as_str())
            .await
            .map_err(|_| "token export: request failed")?;
        if token.access_token.is_empty() {
            return Err("token export: empty accessToken".into());
        }
        let Some(api_key) = &self.mock.api_key else {
            return Ok(token.expires_at.is_some());
        };
        // The export is the user's key, which reads the vendor's API and
        // never expires; the MCP grant beside it expires as the profile says.
        if token.access_token.as_str() != api_key.as_str() || token.expires_at.is_some() {
            return Err("token export: not the user's API key".into());
        }
        let check_url = self
            .app
            .api_key
            .as_ref()
            .and_then(|api_key| Url::parse(&api_key.check_url).ok())
            .ok_or("registry has no api_key.check_url")?;
        let mut url = Url::parse(&self.mock.origin).map_err(|_| "mock origin invalid")?;
        url.set_path(check_url.path());
        url.set_query(check_url.query());
        let response = self
            .http
            .get(url)
            .bearer_auth(api_key)
            .send()
            .await
            .map_err(|_| "api read: request failed")?;
        let status = response.status().as_u16();
        let body = response.text().await.map_err(|_| "api read: read failed")?;
        live::api_read_result(status, &body, false)?;
        Ok(self.profile.token.access_token_lifetime_seconds.is_some())
    }

    async fn gateway(
        &self,
        user: &str,
        method: &'static str,
        params: Value,
    ) -> Result<Value, GatewayError> {
        let upstream = self
            .client()
            .map_err(|_| GatewayError::Local(method, "client setup"))?
            .mcp_upstream(user, self.app.id.as_str());
        let response = self
            .http
            .post(upstream.url.clone())
            .bearer_auth(self.key.as_str())
            .header(header::ACCEPT, "application/json, text/event-stream")
            .json(&json!({"jsonrpc":"2.0", "id":1, "method":method, "params":params}))
            .send()
            .await
            .map_err(|_| GatewayError::Local(method, "request failed"))?;
        let status = response.status();
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let body = response
            .text()
            .await
            .map_err(|_| GatewayError::Local(method, "response failed"))?;
        if !status.is_success() {
            return Err(GatewayError::Http(method, status));
        }
        let mut message = live::rpc_message(&content_type, &body, 1)
            .map_err(|_| GatewayError::Local(method, "invalid JSON-RPC response"))?;
        if let Some(error) = message.get("error") {
            return Err(GatewayError::Rpc(
                method,
                error["code"].as_i64().unwrap_or_default(),
            ));
        }
        Ok(message["result"].take())
    }

    async fn read(&self, user: &str, full: bool) -> Result<(), GatewayError> {
        if full {
            let initialized = self.gateway(user, "initialize", json!({"protocolVersion":"2025-06-18", "capabilities":{}, "clientInfo":{"name":"macro-connect-stack-check", "version":env!("CARGO_PKG_VERSION")}})).await?;
            if initialized["protocolVersion"].as_str().is_none() {
                return Err(GatewayError::Local(
                    "initialize",
                    "missing protocol version",
                ));
            }
            let tools = self.gateway(user, "tools/list", json!({})).await?;
            let (name, _) = self.read_tool();
            if !tools["tools"].as_array().is_some_and(|tools| {
                !tools.is_empty() && tools.iter().any(|tool| tool["name"] == name)
            }) {
                return Err(GatewayError::Local("tools/list", "read tool missing"));
            }
        }
        let (name, arguments) = self.read_tool();
        let result = self
            .gateway(
                user,
                "tools/call",
                json!({"name":name, "arguments":arguments}),
            )
            .await?;
        if result["isError"] == true {
            return Err(GatewayError::Local("tools/call", "result isError"));
        }
        Ok(())
    }

    fn read_tool(&self) -> (&'static str, Value) {
        mock_read(&self.profile, self.app.id.as_str())
    }
}

/// The tool the check reads through and its arguments: the mock MCP server's
/// search, or an API connector's own read of what the mock vendor serves.
fn mock_read(profile: &Profile, app: &str) -> (&'static str, Value) {
    if !profile.discovery.api_only {
        return ("mock_search", json!({"query":"launch"}));
    }
    match app {
        "google_tasks" => ("list_task_lists", json!({})),
        "google_forms" => ("list_forms", json!({})),
        "youtube" => ("list_my_channels", json!({})),
        "slack" => ("list_channels", json!({})),
        "google_meet" => ("list_conference_records", json!({})),
        "autodesk" => ("list_hubs", json!({})),
        "highlevel" => ("list_locations", json!({})),
        _ => ("get_file_metadata", json!({"fileId":"mock-doc-1"})),
    }
}

#[derive(Debug)]
enum GatewayError {
    Http(&'static str, StatusCode),
    Rpc(&'static str, i64),
    Local(&'static str, &'static str),
}
impl std::fmt::Display for GatewayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(step, status) => write!(f, "{step}: gateway HTTP {status}"),
            Self::Rpc(step, code) => write!(f, "{step}: JSON-RPC error {code}"),
            Self::Local(step, reason) => write!(f, "{step}: {reason}"),
        }
    }
}

fn location(response: &reqwest::Response, status: StatusCode, step: &str) -> Result<Url, String> {
    if response.status() != status {
        return Err(format!("{step}: HTTP {}", response.status()));
    }
    let value = response
        .headers()
        .get(header::LOCATION)
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| format!("{step}: missing Location"))?;
    Url::parse(value).map_err(|_| format!("{step}: invalid Location"))
}

/// A page of Connect's connect flow, read whole: a redirect's `Location`,
/// or where a submitted form's answer navigates on to (its meta refresh).
struct Answer {
    status: StatusCode,
    location: Option<String>,
    onward: Option<String>,
    /// The page is Connect's form for a user's API key.
    asks_for_api_key: bool,
}

impl Answer {
    async fn read(response: reqwest::Response) -> Result<Self, String> {
        let status = response.status();
        let location = response
            .headers()
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let body = response
            .text()
            .await
            .map_err(|_| "page body: read failed")?;
        const REFRESH: &str = r#"<meta http-equiv="refresh" content="0;url="#;
        let onward = (status == StatusCode::OK)
            .then(|| {
                let rest = &body[body.find(REFRESH)? + REFRESH.len()..];
                Some(rest[..rest.find('"')?].replace("&amp;", "&"))
            })
            .flatten();
        Ok(Self {
            status,
            location,
            onward,
            asks_for_api_key: crate::asks_for_api_key(&body),
        })
    }

    /// Where Connect sends the user to authorize: a 303, or the onward page.
    fn authorization(&self) -> Result<Url, String> {
        let target = match (self.status, &self.location, &self.onward) {
            (StatusCode::SEE_OTHER, Some(location), _) => location,
            (StatusCode::OK, _, Some(onward)) => onward,
            _ => return Err(format!("authorization redirect: HTTP {}", self.status)),
        };
        Url::parse(target).map_err(|_| "authorization redirect: invalid URL".to_owned())
    }
}

fn starts_at(url: &Url, expected: &str) -> bool {
    Url::parse(expected)
        .is_ok_and(|base| url.origin() == base.origin() && url.path() == base.path())
}
fn query(url: &Url, key: &str) -> Option<String> {
    url.query_pairs()
        .find_map(|(name, value)| (name == key).then(|| value.into_owned()))
}

async fn scenario(ctx: &Context, kind: Scenario) -> Result<(), String> {
    let user = Uuid::now_v7().to_string();
    ctx.connect(&user).await?;
    let expires = ctx.export(&user).await?;
    if matches!(kind, Scenario::Connect | Scenario::Export) {
        return Ok(());
    }
    if kind == Scenario::Mcp {
        let before = ctx.recorded().await?.api_calls;
        ctx.read(&user, true).await.map_err(|e| e.to_string())?;
        if ctx.recorded().await?.api_calls <= before {
            return Err("tools/call did not reach vendor".into());
        }
        return Ok(());
    }
    if kind == Scenario::Revoked {
        ctx.read(&user, true).await.map_err(|e| e.to_string())?;
        ctx.fault(Fault::RevokeAll, 1).await?;
        let _ = ctx.read(&user, false).await;
        return ctx.status(&user, ConnectionStatus::NeedsReauth).await;
    }
    if !expires {
        return Err("token export has no expiresAt".into());
    }
    if kind == Scenario::Refresh {
        let before = ctx.recorded().await?.refreshes;
        ctx.advance().await?;
        ctx.read(&user, false).await.map_err(|e| e.to_string())?;
        if ctx.recorded().await?.refreshes <= before {
            return Err("refresh request did not reach vendor".into());
        }
        return Ok(());
    }
    let fault = match kind {
        Scenario::DeadRefresh => Fault::TokenError("invalid_grant".into()),
        // The client's credentials changed since the user consented.
        Scenario::OtherClient => Fault::TokenError(
            if ctx
                .profile
                .registration
                .confidential_client_auth_methods
                .is_empty()
            {
                "unauthorized_client"
            } else {
                "invalid_client"
            }
            .into(),
        ),
        Scenario::VendorDown => Fault::TokenUnavailable(503),
        Scenario::Connect
        | Scenario::Export
        | Scenario::Mcp
        | Scenario::Refresh
        | Scenario::Revoked => {
            unreachable!("answered above")
        }
    };
    if kind == Scenario::VendorDown {
        // One blip: Connect tries the refresh again and the read works.
        ctx.advance().await?;
        ctx.fault(fault.clone(), 1).await?;
        ctx.read(&user, false)
            .await
            .map_err(|e| format!("a vendor blip failed the read: {e}"))?;
    }
    // A refusal ends the grant on the first answer; an outage outlasts
    // the four tries of a refresh a request waits on.
    let times = if kind == Scenario::VendorDown { 4 } else { 1 };
    ctx.advance().await?;
    ctx.fault(fault, times).await?;
    let answer = ctx.read(&user, false).await;
    if kind == Scenario::VendorDown {
        // The vendor's outage, as Connect's token export reports it too.
        if !matches!(answer, Err(GatewayError::Http(_, StatusCode::BAD_GATEWAY))) {
            return Err("gateway did not answer the vendor's outage with 502".into());
        }
        ctx.status(&user, ConnectionStatus::Active).await?;
        ctx.read(&user, false)
            .await
            .map_err(|e| format!("retry: {e}"))?;
    } else {
        if !matches!(answer, Err(GatewayError::Http(_, StatusCode::CONFLICT))) {
            return Err("gateway did not answer the dead grant with 409 needs_reauth".into());
        }
        ctx.status(&user, ConnectionStatus::NeedsReauth).await?;
    }
    Ok(())
}

async fn check_app(ctx: Context) -> AppReport {
    let app = ctx.app.id.to_string();
    let selected = scenarios(&ctx.profile, &ctx.app);
    for kind in &selected {
        if let Err(error) = scenario(&ctx, *kind).await {
            return AppReport {
                app,
                outcome: Outcome::Fail,
                reason: live::clean(&format!("{}: {error}", kind.name()), &[ctx.key.as_str()]),
                refreshed: None,
                read: None,
                api_read: None,
            };
        }
    }
    AppReport {
        app,
        outcome: Outcome::Pass,
        reason: format!("{} scenarios passed", selected.len()),
        refreshed: Some(selected.contains(&Scenario::Refresh)),
        read: Some(ctx.read_tool().0.into()),
        api_read: None,
    }
}

pub(crate) async fn run(
    base: Url,
    redirect: Url,
    path: PathBuf,
    key: Zeroizing<String>,
    selected: Vec<String>,
    json: bool,
) -> ExitCode {
    let manifest: Manifest = match std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
    {
        Some(manifest) => manifest,
        None => {
            eprintln!("manifest could not be read or parsed");
            return ExitCode::FAILURE;
        }
    };
    let registry = match all_apps() {
        Ok(apps) => apps,
        Err(_) => {
            eprintln!("registry could not be loaded");
            return ExitCode::FAILURE;
        }
    };
    let catalog: BTreeMap<_, _> = registry
        .iter()
        .map(|app| (app.id.to_string(), app))
        .collect();
    let requested: BTreeSet<String> = if selected.is_empty() {
        manifest.apps.keys().cloned().collect()
    } else {
        selected.into_iter().collect()
    };
    if requested.is_empty() {
        eprintln!("manifest has no apps to check");
        return ExitCode::FAILURE;
    }
    let http = match Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        Ok(http) => http,
        Err(_) => {
            eprintln!("HTTP client setup failed");
            return ExitCode::FAILURE;
        }
    };
    let checked_at = live::rfc3339(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs()),
    );
    let mut tasks = JoinSet::new();
    let mut reports = Vec::new();
    for id in requested {
        let Some(mock) = manifest.apps.get(&id).cloned() else {
            eprintln!("{id}: absent from manifest");
            return ExitCode::FAILURE;
        };
        let Some(app) = catalog.get(&id).cloned() else {
            eprintln!("{id}: absent from registry");
            return ExitCode::FAILURE;
        };
        let profile = match load_profile(&profiles_dir().join(format!("{id}.toml"))) {
            Ok(profile) => profile,
            Err(_) => {
                eprintln!("{id}: profile could not be loaded");
                return ExitCode::FAILURE;
            }
        };
        let context = Context {
            app: app.clone(),
            mock,
            profile,
            base: base.clone(),
            redirect: redirect.clone(),
            key: key.clone(),
            http: http.clone(),
        };
        tasks.spawn(async move { check_app(context).await });
        if tasks.len() >= 8
            && let Some(result) = tasks.join_next().await
        {
            match result {
                Ok(report) => reports.push(report),
                Err(_) => {
                    eprintln!("app check task failed");
                    return ExitCode::FAILURE;
                }
            }
        }
    }
    while let Some(result) = tasks.join_next().await {
        match result {
            Ok(report) => reports.push(report),
            Err(_) => {
                eprintln!("app check task failed");
                return ExitCode::FAILURE;
            }
        }
    }
    reports.sort_by(|a, b| a.app.cmp(&b.app));
    let report = Report {
        base_url: base.to_string(),
        user: "fresh mock users".into(),
        checked_at,
        apps: reports,
    };
    if json {
        println!("{:#}", report.json());
    } else {
        print!("{}", report.text());
    }
    ExitCode::from(report.exit_status())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_follows_profile() {
        let profile = load_profile(&profiles_dir().join("github.toml")).expect("profile");
        let app = all_apps()
            .expect("registry")
            .iter()
            .find(|app| app.id.as_str() == "github")
            .expect("github");
        let selected = scenarios(&profile, app);
        assert!(selected.contains(&Scenario::Connect));
        assert!(selected.contains(&Scenario::Revoked));
        assert_eq!(
            selected.contains(&Scenario::Refresh),
            profile.token.refresh != Refresh::None
                && profile.token.access_token_lifetime_seconds.is_some()
        );
        assert!(!selected.contains(&Scenario::DeadRefresh));

        let profile = load_profile(&profiles_dir().join("airtable.toml")).expect("profile");
        let app = all_apps()
            .expect("registry")
            .iter()
            .find(|app| app.id.as_str() == "airtable")
            .expect("airtable");
        let selected = scenarios(&profile, app);
        assert!(selected.contains(&Scenario::Refresh));
        assert!(selected.contains(&Scenario::DeadRefresh));
        assert!(selected.contains(&Scenario::VendorDown));
    }

    #[test]
    fn reads_follow_the_connector() {
        let profile =
            |app: &str| load_profile(&profiles_dir().join(format!("{app}.toml"))).expect("profile");
        assert_eq!(mock_read(&profile("github"), "github").0, "mock_search");
        assert_eq!(
            mock_read(&profile("google_drive"), "google_drive"),
            ("get_file_metadata", json!({"fileId":"mock-doc-1"}))
        );
        assert_eq!(
            mock_read(&profile("autodesk"), "autodesk"),
            ("list_hubs", json!({}))
        );
    }

    #[test]
    fn url_checks_compare_origin_and_path() {
        let right = Url::parse("http://127.0.0.1:1234/oauth/authorize?state=x").expect("URL");
        assert!(starts_at(&right, "http://127.0.0.1:1234/oauth/authorize"));
        assert!(!starts_at(&right, "http://127.0.0.1:4321/oauth/authorize"));
        assert!(!starts_at(&right, "http://127.0.0.1:1234/oauth"));
        assert_eq!(query(&right, "state").as_deref(), Some("x"));
    }

    #[test]
    fn report_uses_live_check_shape() {
        let report = Report {
            base_url: "http://localhost:8080/".into(),
            user: "fresh mock users".into(),
            checked_at: "2026-11-12T00:00:00Z".into(),
            apps: vec![AppReport {
                app: "github".into(),
                outcome: Outcome::Fail,
                reason: "mcp: tools/list failed".into(),
                refreshed: None,
                read: None,
                api_read: None,
            }],
        };
        assert_eq!(
            report.text(),
            "FAIL github: mcp: tools/list failed\nSUMMARY pass=0 fail=1 skip=0\n"
        );
        assert_eq!(report.json()["apps"][0]["result"], "fail");
        assert_eq!(report.json()["fail"], 1);
        assert_eq!(report.exit_status(), 1);
    }
}
