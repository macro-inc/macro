//! `--acceptance`: each live app's authorization page, through Connect.

use std::process::ExitCode;

use connect_client::ConnectClient;
use reqwest::{Client, StatusCode, header};
use url::Url;

use crate::checks::query_value;

/// Checks each app in `apps` up to its vendor's authorization page (or
/// Connect's own page before it), and prints a table of the results.
pub(crate) async fn run_acceptance(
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
pub(crate) async fn check_api_key_page(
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
pub(crate) fn asks_for_api_key(body: &str) -> bool {
    body.contains("<form") && (body.contains("name=api_key") || body.contains(r#"name="api_key""#))
}

pub(crate) fn is_login_redirect(target: &Url) -> bool {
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

pub(crate) fn oauth_error_in_body(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    lower.contains("invalid_client") || lower.contains("invalid_redirect_uri")
}

pub(crate) async fn response_body(response: reqwest::Response) -> Result<String, String> {
    response.text().await.map_err(|error| error.to_string())
}

pub(crate) fn response_excerpt(body: &str) -> String {
    body.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(240)
        .collect()
}
