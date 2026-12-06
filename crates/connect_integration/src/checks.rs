//! The default run: the checks every Connect must pass, or `--acceptance`.

use std::{collections::BTreeSet, process::ExitCode, time::Duration};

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

use crate::acceptance::{check_api_key_page, run_acceptance};

/// The default run's settings, checked by [`crate::run`].
pub(crate) struct Config {
    pub(crate) base: Url,
    pub(crate) public_url: Url,
    pub(crate) redirect_origin: Url,
    pub(crate) customer_key: Zeroizing<String>,
    pub(crate) follow_vendor: bool,
    pub(crate) acceptance: bool,
    pub(crate) dcr_only: bool,
}

pub(crate) type Check = Result<(), String>;

pub(crate) fn record(failures: &mut usize, name: &str, result: Check) {
    match result {
        Ok(()) => println!("PASS {name}: ok"),
        Err(reason) => {
            println!("FAIL {name}: {reason}");
            *failures += 1;
        }
    }
}

pub(crate) fn route(base: &Url, path: &str) -> Url {
    base.join(path).expect("fixed route is a valid URL")
}

pub(crate) fn query_value<'a>(url: &'a Url, name: &str) -> Option<std::borrow::Cow<'a, str>> {
    url.query_pairs()
        .find_map(|(key, value)| (key == name).then_some(value))
}

/// Runs the default checks, or `--acceptance`'s, and reports each on stdout.
pub(crate) async fn run(config: Config) -> ExitCode {
    let Config {
        base,
        public_url,
        redirect_origin,
        customer_key,
        follow_vendor,
        acceptance,
        dcr_only,
    } = config;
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
    if acceptance {
        let selected: Vec<_> = live
            .iter()
            .copied()
            .filter(|app| !dcr_only || app.client_registration == ClientRegistration::Dcr)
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
                        // (connect_connections' outbound/oauth/discovery.rs). Then only the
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
                if follow_vendor {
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
