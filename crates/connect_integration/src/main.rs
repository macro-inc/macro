//! Run opt-in checks against a live Connect API.

mod live;
mod load;
mod mock_stack;
#[cfg(test)]
mod test;

use std::{collections::BTreeSet, path::PathBuf, process::ExitCode, time::Duration};

use clap::Parser;
use connect_client::{
    ConnectClient,
    wire::{ConnectSessionRequest, ErrorResponse, McpErrorResponse},
};
use connect_registry::{ClientRegistration, Connector, Status, all_apps};
use reqwest::{Client, StatusCode, header};
use rmcp::transport::auth::{AuthError, AuthorizationManager};
use url::Url;
use uuid::Uuid;
use zeroize::Zeroizing;

#[derive(Parser)]
struct Args {
    #[arg(long)]
    base_url: Url,
    #[arg(long)]
    public_url: Option<Url>,
    #[arg(long, required_unless_present_any = ["live", "load"])]
    redirect_origin: Option<Url>,
    #[arg(long)]
    follow_vendor: bool,
    #[arg(long)]
    acceptance: bool,
    #[arg(long, requires = "acceptance")]
    dcr_only: bool,
    /// Read real data through Connect for `--user`'s real connections.
    #[arg(
        long,
        requires = "user",
        conflicts_with_all = ["acceptance", "follow_vendor", "mock_stack", "load"]
    )]
    live: bool,
    /// Send fixed-rate MCP gateway traffic for one user's connections.
    #[arg(
        long,
        requires_all = ["user", "app", "rps", "duration_secs"],
        conflicts_with_all = ["live", "acceptance", "follow_vendor", "mock_stack"]
    )]
    load: bool,
    /// Exercise a running Connect and mock-vendor stack over HTTP.
    #[arg(long, requires = "manifest", conflicts_with_all = ["acceptance", "follow_vendor"])]
    mock_stack: bool,
    /// Manifest written by `connect-vendor-mocks`.
    #[arg(long, requires = "mock_stack")]
    manifest: Option<PathBuf>,
    /// The external user ID whose connections `--live` or `--load` checks.
    #[arg(long)]
    user: Option<String>,
    /// An app `--live`, `--load`, or `--mock-stack` checks; repeatable.
    #[arg(long)]
    app: Vec<String>,
    /// Requests per second in load mode.
    #[arg(long, requires = "load")]
    rps: Option<f64>,
    /// Seconds to send requests in load mode.
    #[arg(long, requires = "load")]
    duration_secs: Option<u64>,
    /// Permit load against an app backed by a vendor MCP server.
    #[arg(long, requires = "load")]
    allow_vendor_mcp: bool,
    /// Print the `--live`, `--load`, or `--mock-stack` report as JSON.
    #[arg(long)]
    json: bool,
}

/// The customer key, from `CONNECT_IT_CUSTOMER_KEY` only: a command line is
/// readable by every process on the machine, so there is no flag for it.
fn customer_key(environment: Option<String>) -> Option<String> {
    environment.filter(|key| !key.is_empty())
}

fn is_origin(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none()
}

type Check = Result<(), String>;

fn record(failures: &mut usize, name: &str, result: Check) {
    match result {
        Ok(()) => println!("PASS {name}: ok"),
        Err(reason) => {
            println!("FAIL {name}: {reason}");
            *failures += 1;
        }
    }
}

fn route(base: &Url, path: &str) -> Url {
    base.join(path).expect("fixed route is a valid URL")
}

fn query_value<'a>(url: &'a Url, name: &str) -> Option<std::borrow::Cow<'a, str>> {
    url.query_pairs()
        .find_map(|(key, value)| (key == name).then_some(value))
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = Args::parse();
    #[expect(
        clippy::disallowed_methods,
        reason = "an opt-in test binary, not the service: it has no config loader"
    )]
    let environment_key = std::env::var("CONNECT_IT_CUSTOMER_KEY").ok();
    let Some(customer_key) = customer_key(environment_key).map(Zeroizing::new) else {
        eprintln!("CONNECT_IT_CUSTOMER_KEY is required");
        return ExitCode::FAILURE;
    };
    let base = args.base_url;
    if args.live {
        // clap requires --user with --live.
        let user = args.user.unwrap_or_default();
        return run_live(base, customer_key, user, args.app, args.json).await;
    }
    if args.load {
        return load::run(load::Config {
            base,
            key: customer_key,
            user: args.user.unwrap_or_default(),
            apps: args.app,
            rps: args.rps.unwrap_or_default(),
            duration_secs: args.duration_secs.unwrap_or_default(),
            json: args.json,
            allow_vendor_mcp: args.allow_vendor_mcp,
        })
        .await;
    }
    if args.mock_stack {
        let Some(redirect_origin) = args.redirect_origin else {
            eprintln!("--redirect-origin is required");
            return ExitCode::FAILURE;
        };
        if !is_origin(&base) || !is_origin(&redirect_origin) {
            eprintln!("base URL and redirect origin must be HTTP(S) origins");
            return ExitCode::FAILURE;
        }
        // clap requires --manifest with --mock-stack.
        return mock_stack::run(
            base,
            redirect_origin,
            args.manifest.unwrap_or_default(),
            customer_key,
            args.app,
            args.json,
        )
        .await;
    }
    if !args.app.is_empty() || args.json {
        eprintln!("--app and --json require --live or --mock-stack");
        return ExitCode::FAILURE;
    }
    let public_url = args.public_url.unwrap_or_else(|| base.clone());
    let Some(redirect_origin) = args.redirect_origin else {
        eprintln!("--redirect-origin is required");
        return ExitCode::FAILURE;
    };
    if !is_origin(&base) || !is_origin(&public_url) || !is_origin(&redirect_origin) {
        eprintln!("base URL, public URL, and redirect origin must be HTTP(S) origins");
        return ExitCode::FAILURE;
    }
    if args.follow_vendor && !args.acceptance && base.scheme() != "https" {
        eprintln!("--follow-vendor requires a public HTTPS base URL");
        return ExitCode::FAILURE;
    }
    let http = match Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        Ok(http) => http,
        Err(error) => {
            eprintln!("HTTP client setup failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    let client = match ConnectClient::new(base.as_str(), customer_key.as_str()) {
        Ok(client) => client,
        Err(error) => {
            eprintln!("Connect client setup failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    let user_id = Uuid::now_v7().to_string();
    let redirect_url = route(&redirect_origin, "connect-integration/callback").to_string();
    let mut failures = 0;

    record(
        &mut failures,
        "health",
        async {
            let response = http
                .get(route(&base, "health"))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            (response.status() == StatusCode::OK)
                .then_some(())
                .ok_or_else(|| format!("expected 200, got {}", response.status()))
        }
        .await,
    );

    let apps = match all_apps() {
        Ok(apps) => apps,
        Err(error) => {
            record(&mut failures, "catalog", Err(error.to_string()));
            return ExitCode::FAILURE;
        }
    };
    let live: Vec<_> = apps
        .iter()
        .filter(|app| app.status == Status::Live)
        .collect();
    if args.acceptance {
        let selected: Vec<_> = live
            .iter()
            .copied()
            .filter(|app| !args.dcr_only || app.client_registration == ClientRegistration::Dcr)
            .collect();
        return run_acceptance(
            &client,
            &http,
            &base,
            &public_url,
            &user_id,
            &redirect_url,
            &selected,
        )
        .await;
    }
    record(
        &mut failures,
        "catalog",
        async {
            let entries = client.catalog().await.map_err(|e| e.to_string())?;
            let expected: BTreeSet<_> = live.iter().map(|app| app.id.as_str()).collect();
            let actual: BTreeSet<_> = entries.iter().map(|entry| entry.id.as_str()).collect();
            if actual != expected || entries.len() != expected.len() {
                return Err(format!(
                    "live app IDs differ: expected {expected:?}, got {actual:?}"
                ));
            }
            for entry in entries {
                if let Some(icon_url) = entry.icon_url {
                    let url = base
                        .join(&icon_url)
                        .map_err(|e| format!("{} icon URL: {e}", entry.id))?;
                    let response = http.get(url).send().await.map_err(|e| e.to_string())?;
                    if response.status() != StatusCode::OK
                        || !response
                            .headers()
                            .get(header::CONTENT_TYPE)
                            .is_some_and(|value| {
                                value
                                    .to_str()
                                    .is_ok_and(|value| value.starts_with("image/svg+xml"))
                            })
                    {
                        return Err(format!(
                            "{} icon is not served as SVG: {}",
                            entry.id,
                            response.status()
                        ));
                    }
                    let body = response.text().await.map_err(|e| e.to_string())?;
                    if !body.contains("<svg") {
                        return Err(format!("{} icon response has no SVG element", entry.id));
                    }
                }
            }
            Ok(())
        }
        .await,
    );

    record(
        &mut failures,
        "auth",
        async {
            let path = format!("v1/users/{user_id}/connections");
            for authorization in [None, Some("Bearer ck_invalid")] {
                let mut request = http.get(route(&base, &path));
                if let Some(value) = authorization {
                    request = request.header(header::AUTHORIZATION, value);
                }
                let response = request.send().await.map_err(|e| e.to_string())?;
                if response.status() != StatusCode::UNAUTHORIZED {
                    return Err(format!(
                        "missing or wrong key got {} instead of 401",
                        response.status()
                    ));
                }
            }
            Ok(())
        }
        .await,
    );

    record(
        &mut failures,
        "connections_empty",
        async {
            let connections = client
                .connections(&user_id)
                .await
                .map_err(|e| e.to_string())?;
            if !connections.is_empty() {
                return Err(format!("fresh user has {} connections", connections.len()));
            }
            match client.delete_connection(&user_id, "missing-app").await {
                Err(connect_client::Error::NotConnected) => Ok(()),
                Ok(_) => {
                    Err("deleting missing connection succeeded; expected 404 not_found".into())
                }
                Err(error) => Err(format!("deleting missing connection: {error}")),
            }
        }
        .await,
    );

    record(
        &mut failures,
        "connections_listing",
        async {
            let _summary = client
                .connections_summary()
                .await
                .map_err(|e| e.to_string())?;
            let all = client
                .all_connections(connect_client::wire::ConnectionsQuery {
                    limit: Some(500),
                    cursor: None,
                    app_id: None,
                    status: None,
                })
                .await
                .map_err(|e| e.to_string())?;
            if all.iter().any(|item| item.external_user_id == user_id) {
                return Err("fresh user appeared in customer connections".into());
            }
            let first = client
                .list_connections(connect_client::wire::ConnectionsQuery {
                    limit: Some(1),
                    cursor: None,
                    app_id: None,
                    status: None,
                })
                .await
                .map_err(|e| e.to_string())?;
            let filtered = client
                .list_connections(connect_client::wire::ConnectionsQuery {
                    limit: Some(1),
                    cursor: first.next_cursor,
                    app_id: Some("notion".into()),
                    status: Some(connect_client::wire::ConnectionStatus::Active),
                })
                .await
                .map_err(|e| e.to_string())?;
            if filtered
                .items
                .iter()
                .any(|item| item.external_user_id == user_id)
            {
                return Err("fresh user appeared in filtered connections".into());
            }
            let all_users = client
                .all_users(connect_client::wire::UsersQuery {
                    limit: Some(500),
                    cursor: None,
                    app_id: None,
                    status: None,
                })
                .await
                .map_err(|e| e.to_string())?;
            if all_users
                .iter()
                .any(|item| item.external_user_id == user_id)
            {
                return Err("fresh user appeared in customer users".into());
            }
            let first_users = client
                .list_users(connect_client::wire::UsersQuery {
                    limit: Some(1),
                    cursor: None,
                    app_id: None,
                    status: None,
                })
                .await
                .map_err(|e| e.to_string())?;
            let filtered_users = client
                .list_users(connect_client::wire::UsersQuery {
                    limit: Some(1),
                    cursor: first_users.next_cursor,
                    app_id: Some("notion".into()),
                    status: Some(connect_client::wire::ConnectionStatus::Active),
                })
                .await
                .map_err(|e| e.to_string())?;
            if filtered_users
                .items
                .iter()
                .any(|item| item.external_user_id == user_id)
            {
                return Err("fresh user appeared in filtered users".into());
            }
            Ok(())
        }
        .await,
    );

    record(
        &mut failures,
        "client_metadata",
        async {
            let response = http
                .get(route(&base, "v1/oauth/client-metadata.json"))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if response.status() != StatusCode::OK {
                return Err(format!("expected 200, got {}", response.status()));
            }
            let metadata: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
            let client_id = route(&base, "v1/oauth/client-metadata.json").to_string();
            let callback = route(&base, "v1/oauth/callback").to_string();
            if metadata["client_id"] != client_id
                || metadata["redirect_uris"] != serde_json::json!([callback])
            {
                return Err("client_id or redirect_uris do not use base URL".into());
            }
            if metadata["response_types"] != serde_json::json!(["code"])
                || metadata["token_endpoint_auth_method"] != "none"
            {
                return Err("OAuth client metadata is incomplete".into());
            }
            Ok(())
        }
        .await,
    );

    record(
        &mut failures,
        "session_rules",
        async {
            for (app_id, redirect_url, status, code) in [
                (
                    live.first().ok_or("registry has no live apps")?.id.as_str(),
                    "https://outside.example/callback",
                    StatusCode::BAD_REQUEST,
                    "redirect_origin_not_allowed",
                ),
                (
                    "unknown-app",
                    redirect_url.as_str(),
                    StatusCode::BAD_REQUEST,
                    "app_not_live",
                ),
            ] {
                let response = http
                    .post(route(&base, "v1/connect-sessions"))
                    .bearer_auth(customer_key.as_str())
                    .json(&ConnectSessionRequest {
                        external_user_id: user_id.clone(),
                        app_id: app_id.to_owned(),
                        redirect_url: Some(redirect_url.to_owned()),
                    })
                    .send()
                    .await
                    .map_err(|e| e.to_string())?;
                let actual_status = response.status();
                let body: ErrorResponse = response.json().await.map_err(|e| e.to_string())?;
                if actual_status != status || body.error != code {
                    return Err(format!(
                        "{app_id}: expected {status} {code}, got {actual_status} {}",
                        body.error
                    ));
                }
            }
            Ok(())
        }
        .await,
    );

    for app in live.iter().filter(|app| {
        base.scheme() == "https" || app.client_registration == ClientRegistration::Cimd
    }) {
        let name = format!("authorize_{}", app.id);
        record(
            &mut failures,
            &name,
            async {
                let session = client
                    .create_connect_session(&user_id, app.id.as_str(), &redirect_url)
                    .await
                    .map_err(|e| e.to_string())?;
                let connect_url = Url::parse(&session.connect_url).map_err(|e| e.to_string())?;
                if connect_url.origin() != base.origin()
                    || !connect_url.path().starts_with("/v1/connect/")
                {
                    return Err("connect_url does not point to this Connect host".into());
                }
                // The MCP consent is OAuth, but the user's key comes first,
                // and only a real user has one.
                if app.api_key.is_some() {
                    return check_api_key_page(&http, connect_url, app)
                        .await
                        .map(|_| ());
                }
                let response = http
                    .get(connect_url)
                    .send()
                    .await
                    .map_err(|e| e.to_string())?;
                if response.status() != StatusCode::SEE_OTHER {
                    return Err(format!("expected 303, got {}", response.status()));
                }
                let location = response
                    .headers()
                    .get(header::LOCATION)
                    .ok_or("missing Location")?
                    .to_str()
                    .map_err(|e| e.to_string())?;
                let authorization = Url::parse(location).map_err(|e| e.to_string())?;
                let on_endpoint = |endpoint: &str| {
                    Url::parse(endpoint).is_ok_and(|endpoint| {
                        authorization.origin() == endpoint.origin()
                            && authorization.path() == endpoint.path()
                    })
                };
                let targets_vendor = if app.connector == Connector::Api {
                    let api = app.api.as_ref().ok_or("API connector has no [api]")?;
                    on_endpoint(&api.authorization_url)
                } else {
                    let manager = AuthorizationManager::new(&app.mcp_url)
                        .await
                        .map_err(|e| e.to_string())?;
                    match manager.resolve_metadata().await {
                        Ok(resolution) => on_endpoint(&resolution.metadata.authorization_endpoint),
                        // rmcp wants the issuer to be the exact path it fetched the
                        // document under; Connect takes an issuer on the same origin
                        // (connect_api's outbound/oauth/discovery.rs). Then only the
                        // origin can be checked from here.
                        Err(AuthError::AuthorizationServerMismatch {
                            received_issuer, ..
                        }) => Url::parse(&received_issuer)
                            .is_ok_and(|issuer| issuer.origin() == authorization.origin()),
                        Err(e) => return Err(e.to_string()),
                    }
                };
                if !targets_vendor {
                    return Err("redirect does not target vendor authorization endpoint".into());
                }
                let callback = route(&base, "v1/oauth/callback");
                for (key, expected) in [
                    ("response_type", "code"),
                    ("code_challenge_method", "S256"),
                    ("redirect_uri", callback.as_str()),
                ] {
                    if query_value(&authorization, key).as_deref() != Some(expected) {
                        return Err(format!("missing or incorrect {key}"));
                    }
                }
                let challenge = query_value(&authorization, "code_challenge")
                    .ok_or("missing code_challenge")?;
                if challenge.len() != 43
                    || !challenge
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
                {
                    return Err("invalid PKCE S256 challenge".into());
                }
                if query_value(&authorization, "state").is_none_or(|value| value.is_empty()) {
                    return Err("missing state".into());
                }
                let client_id =
                    query_value(&authorization, "client_id").ok_or("missing client_id")?;
                match app.client_registration {
                    ClientRegistration::Cimd => {
                        if client_id != route(&base, "v1/oauth/client-metadata.json").as_str() {
                            return Err("CIMD client_id does not match Connect metadata URL".into());
                        }
                    }
                    ClientRegistration::Dcr
                    | ClientRegistration::OwnApp
                    | ClientRegistration::CustomerApp => {}
                    ClientRegistration::ApiKey => {
                        return Err("API-key app has no OAuth client".into());
                    }
                }
                if args.follow_vendor {
                    let vendor_response = http
                        .get(authorization)
                        .send()
                        .await
                        .map_err(|e| e.to_string())?;
                    if !vendor_response.status().is_success()
                        && !vendor_response.status().is_redirection()
                    {
                        return Err(format!(
                            "vendor returned OAuth error status {}",
                            vendor_response.status()
                        ));
                    }
                    if let Some(location) = vendor_response.headers().get(header::LOCATION) {
                        let location = location.to_str().map_err(|e| e.to_string())?;
                        let url = vendor_response
                            .url()
                            .join(location)
                            .map_err(|e| e.to_string())?;
                        if query_value(&url, "error").is_some() {
                            return Err("vendor redirect contains OAuth error".into());
                        }
                    }
                    if query_value(vendor_response.url(), "error").is_some() {
                        return Err("vendor response contains OAuth error".into());
                    }
                }
                Ok(())
            }
            .await,
        );
    }

    record(
        &mut failures,
        "gateway_unconnected",
        async {
            let app_id = live.first().ok_or("registry has no live apps")?.id.as_str();
            let upstream = client.mcp_upstream(&user_id, app_id);
            let response = http
                .get(upstream.url.clone())
                .bearer_auth(&upstream.bearer_token)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let status = response.status();
            let body: McpErrorResponse = response.json().await.map_err(|e| e.to_string())?;
            if status != StatusCode::NOT_FOUND || body.error != "not_found" || body.app_id != app_id
            {
                return Err(format!(
                    "expected 404 not_found for {app_id}, got {status} {}",
                    body.error
                ));
            }
            Ok(())
        }
        .await,
    );

    if failures == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// `--live`: the apps to check, the checks, and the report.
async fn run_live(
    base: Url,
    customer_key: Zeroizing<String>,
    user: String,
    selected: Vec<String>,
    json: bool,
) -> ExitCode {
    if !is_origin(&base) {
        eprintln!("base URL must be an HTTP(S) origin");
        return ExitCode::FAILURE;
    }
    let registry = match all_apps() {
        Ok(apps) => apps,
        Err(error) => {
            eprintln!("registry: {error}");
            return ExitCode::FAILURE;
        }
    };
    let apps = match live_apps(registry, &selected) {
        Ok(apps) => apps,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let config = live::Config {
        base,
        customer_key,
        user,
        apps,
    };
    let report = match live::run(&config).await {
        Ok(report) => report,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    if json {
        println!("{:#}", report.json());
    } else {
        print!("{}", report.text());
    }
    ExitCode::from(report.exit_status())
}

/// The apps `--live` checks: each `--app`, which must be live in the registry
/// (Connect serves no other), or every live app when none is named.
fn live_apps(
    registry: &[connect_registry::App],
    selected: &[String],
) -> Result<Vec<String>, String> {
    let live: Vec<_> = registry
        .iter()
        .filter(|app| app.status == Status::Live)
        .map(|app| app.id.as_str())
        .collect();
    if selected.is_empty() {
        return Ok(live.into_iter().map(str::to_owned).collect());
    }
    if let Some(unknown) = selected.iter().find(|app| !live.contains(&app.as_str())) {
        return Err(format!("--app {unknown}: not a live app in the registry"));
    }
    let mut apps: Vec<String> = Vec::with_capacity(selected.len());
    for app in selected {
        if !apps.contains(app) {
            apps.push(app.clone());
        }
    }
    Ok(apps)
}

async fn run_acceptance(
    client: &ConnectClient,
    http: &Client,
    base: &Url,
    public_url: &Url,
    user_id: &str,
    redirect_url: &str,
    apps: &[&connect_registry::App],
) -> ExitCode {
    let mut failures = 0;
    let mut rows = Vec::with_capacity(apps.len());
    for app in apps {
        let result = async {
            let session = client
                .create_connect_session(user_id, app.id.as_str(), redirect_url)
                .await
                .map_err(|error| format!("connect session: {error}"))?;
            let connect_url =
                Url::parse(&session.connect_url).map_err(|error| error.to_string())?;
            if connect_url.origin() != public_url.origin()
                || !connect_url.path().starts_with("/v1/connect/")
            {
                return Err("connect session returned an unexpected URL".to_owned());
            }
            let local_connect_url = base
                .join(connect_url.path())
                .map_err(|error| error.to_string())?;
            if app.api_key.is_some() {
                return check_api_key_page(http, local_connect_url, app).await;
            }
            let connect_response = http
                .get(local_connect_url)
                .send()
                .await
                .map_err(|error| error.to_string())?;
            if connect_response.status() != StatusCode::SEE_OTHER {
                let status = connect_response.status();
                let body = response_body(connect_response).await?;
                // An app whose organization must allow Connect first (Datadog) stops at
                // Connect's own page of admin steps; the vendor comes after a person
                // continues, which this check doesn't do.
                if status == StatusCode::OK
                    && app.org_setup.as_ref().is_some_and(|setup| {
                        setup.required && body.contains(setup.settings_url.as_str())
                    })
                {
                    return Ok("200 OK Connect's org setup page".to_owned());
                }
                return Err(format!(
                    "Connect returned {status}: {}",
                    response_excerpt(&body)
                ));
            }
            let location = connect_response
                .headers()
                .get(header::LOCATION)
                .ok_or("Connect response has no Location")?
                .to_str()
                .map_err(|error| error.to_string())?;
            let authorization = Url::parse(location).map_err(|error| error.to_string())?;
            if query_value(&authorization, "error").is_some() {
                return Err("vendor authorization URL contains OAuth error".to_owned());
            }
            let mut next = authorization;
            for _ in 0..5 {
                let vendor_response = http
                    .get(next)
                    .send()
                    .await
                    .map_err(|error| error.to_string())?;
                let status = vendor_response.status();
                if status.is_redirection() {
                    let location = vendor_response
                        .headers()
                        .get(header::LOCATION)
                        .ok_or("vendor redirect has no Location")?
                        .to_str()
                        .map_err(|error| error.to_string())?;
                    let target = vendor_response
                        .url()
                        .join(location)
                        .map_err(|error| error.to_string())?;
                    if query_value(&target, "error").is_some() {
                        return Err(format!(
                            "vendor redirected with OAuth error to {}",
                            target.path()
                        ));
                    }
                    if is_login_redirect(&target) {
                        return Ok(format!(
                            "{status} login redirect to {}",
                            target.host_str().unwrap_or_default()
                        ));
                    }
                    next = target;
                    continue;
                }
                let is_html = vendor_response
                    .headers()
                    .get(header::CONTENT_TYPE)
                    .is_some_and(|value| {
                        value
                            .to_str()
                            .is_ok_and(|value| value.starts_with("text/html"))
                    });
                let body = response_body(vendor_response).await?;
                if !status.is_success() || oauth_error_in_body(&body) {
                    return Err(format!(
                        "vendor returned {status}: {}",
                        response_excerpt(&body)
                    ));
                }
                if !is_html {
                    return Err(format!(
                        "vendor returned {status} without an HTML sign-in page: {}",
                        response_excerpt(&body)
                    ));
                }
                return Ok(format!("{status} sign-in or consent page"));
            }
            Err("vendor redirected more than five times without a sign-in page".to_owned())
        }
        .await;
        match result {
            Ok(note) => rows.push((app.id.as_str(), "PASS", note)),
            Err(note) => {
                failures += 1;
                rows.push((app.id.as_str(), "FAIL", note));
            }
        }
    }
    println!("app | result | response");
    println!("--- | --- | ---");
    for (app, result, note) in rows {
        println!("{app} | {result} | {}", note.replace('|', "\\|"));
    }
    if failures == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// An app whose API takes the user's key (`[api_key]`) shows Connect's key
/// page before its MCP consent, which is OAuth like any other app's. A real
/// key is a user's, so a check stops at the page: it asks for the key, and a
/// value without the vendor's prefix is refused there, with the page again,
/// before any request reaches the vendor.
async fn check_api_key_page(
    http: &Client,
    connect_url: Url,
    app: &connect_registry::App,
) -> Result<String, String> {
    let response = http
        .get(connect_url.clone())
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = response.status();
    let body = response_body(response).await?;
    if status != StatusCode::OK || !asks_for_api_key(&body) {
        return Err(format!(
            "expected Connect's API key page, got {status}: {}",
            response_excerpt(&body)
        ));
    }
    let Some(prefix) = app.api_key.as_ref().and_then(|key| key.prefix.as_deref()) else {
        // Any value would be checked at the vendor.
        return Ok("200 OK Connect's API key page".to_owned());
    };
    let malformed = format!("not-{prefix}");
    let response = http
        .post(connect_url)
        .form(&[("api_key", malformed.as_str())])
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = response.status();
    let body = response_body(response).await?;
    if status != StatusCode::BAD_REQUEST || !asks_for_api_key(&body) {
        return Err(format!(
            "a key without {prefix} was not refused on the page: {status}: {}",
            response_excerpt(&body)
        ));
    }
    Ok("200 OK Connect's API key page; a malformed key refused".to_owned())
}

/// Whether a page is Connect's form for a user's API key.
fn asks_for_api_key(body: &str) -> bool {
    body.contains("<form") && (body.contains("name=api_key") || body.contains(r#"name="api_key""#))
}

fn is_login_redirect(target: &Url) -> bool {
    let path = target.path().to_ascii_lowercase();
    if ["error", "invalid", "denied"]
        .iter()
        .any(|part| path.contains(part))
    {
        return false;
    }
    [
        "login",
        "signin",
        "sign-in",
        "sign_in",
        "consent",
        "chooselocation",
    ]
    .iter()
    .any(|part| path.contains(part))
}

fn oauth_error_in_body(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    lower.contains("invalid_client") || lower.contains("invalid_redirect_uri")
}

async fn response_body(response: reqwest::Response) -> Result<String, String> {
    response.text().await.map_err(|error| error.to_string())
}

fn response_excerpt(body: &str) -> String {
    body.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(240)
        .collect()
}
