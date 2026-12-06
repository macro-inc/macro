//! The connect flow's pages: starting a session, the setup forms a user
//! fills in before the vendor's consent, and where the flow ends.

use axum::{
    Form, Json,
    extract::{Extension, Path, Query, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
};
use connect_client::wire::{ConnectSessionRequest, ConnectSessionResponse, ErrorResponse};
use serde::Deserialize;

use super::ConnectionsState;
use crate::domain::oauth::{
    ApiKeySetup, CustomerAppSetup, RequiredOrgSetup, TenantClientSetup, TenantSetup,
};
use connect_core::{domain::Error, inbound::api_error};
use connect_site::{render, render::html_escape};

/// The outcome a connect flow reports to the page it ends on.
#[derive(Deserialize)]
pub struct ConnectedQuery {
    status: Option<String>,
    app_id: Option<String>,
    reason: Option<String>,
}

/// Where a connect flow ends when its session named no redirect URL.
pub async fn connected_page(
    State(state): State<ConnectionsState>,
    Query(query): Query<ConnectedQuery>,
) -> Html<String> {
    let app = query.app_id.as_deref().map(|id| {
        state
            .apps
            .iter()
            .find(|app| app.id.as_str() == id)
            .map_or(id, |app| app.name.as_str())
    });
    Html(render::connected(
        query.status.as_deref(),
        app,
        query.reason.as_deref(),
    ))
}

#[utoipa::path(post, path = "/v1/connect-sessions", request_body = ConnectSessionRequest, responses((status = 200, body = ConnectSessionResponse), (status = 400), (status = 401)), security(("customer_key" = [])))]
pub async fn create_connect_session(
    State(state): State<ConnectionsState>,
    Extension(customer_id): Extension<uuid::Uuid>,
    Json(request): Json<ConnectSessionRequest>,
) -> Result<Json<ConnectSessionResponse>, (StatusCode, Json<ErrorResponse>)> {
    let session = state
        .oauth
        .create_session(
            customer_id,
            request.external_user_id.clone(),
            request.app_id,
            request.redirect_url,
        )
        .await
        .map_err(api_error)?;
    // The user is in the body, where `meter` doesn't look.
    if let Err(error) = state
        .customers
        .record_active_user(customer_id, &request.external_user_id)
        .await
    {
        tracing::warn!(%error, %customer_id, "active user was not recorded");
    }
    Ok(Json(ConnectSessionResponse {
        connect_url: session.connect_url,
        expires_at: session.expires_at,
    }))
}

#[utoipa::path(get, path = "/v1/connect/{token}", params(("token" = String, Path)), responses((status = 200, description = "Setup page for an app that connects through the user's own vendor app, needs the user's API key, or needs its organization's admin first"), (status = 303, description = "Redirect to vendor authorization"), (status = 400, description = "Expired-link page")))]
pub async fn authorize_connect(
    State(state): State<ConnectionsState>,
    Path(token): Path<String>,
    Query(query): Query<ConnectQuery>,
) -> Response {
    match state.oauth.customer_app_setup(&token).await {
        Ok(Some(setup)) => return Html(customer_app_page(&setup, None)).into_response(),
        Ok(None) => {}
        Err(error) => return connect_page_error(&state, &token, error).await,
    }
    match state.oauth.tenant_setup(&token).await {
        // Past the org setup page that follows a chosen tenant.
        Ok(Some(setup)) if query.proceed.is_some() && setup.chosen.is_some() => {}
        Ok(Some(setup)) => return Html(tenant_page(&setup, None)).into_response(),
        Ok(None) => {}
        Err(error) => return connect_page_error(&state, &token, error).await,
    }
    match state.oauth.api_key_setup(&token, false).await {
        Ok(Some(setup)) => return Html(api_key_page(&setup, None)).into_response(),
        Ok(None) => {}
        Err(error) => return connect_page_error(&state, &token, error).await,
    }
    if query.proceed.is_none() {
        match state.oauth.required_org_setup(&token).await {
            Ok(Some(setup)) => return Html(org_setup_page(&setup)).into_response(),
            Ok(None) => {}
            Err(error) => return connect_page_error(&state, &token, error).await,
        }
    }
    match state.oauth.authorize(&token).await {
        Ok(url) => Redirect::to(&url).into_response(),
        Err(error) => connect_page_error(&state, &token, error).await,
    }
}

#[derive(Deserialize)]
pub struct ConnectQuery {
    proceed: Option<String>,
}

/// Shown before the vendor's page, whose own error for this tells the user
/// nothing they can act on.
pub fn org_setup_page(setup: &RequiredOrgSetup) -> String {
    let name = html_escape(&setup.app_name);
    let summary = html_escape(&setup.setup.summary);
    let settings_url = html_escape(&setup.setup.settings_url);
    let steps: String = setup
        .setup
        .steps
        .iter()
        .map(|step| format!("<li>{}</li>", html_escape(step)))
        .collect();
    let allowlist = setup.allowlist_url.as_deref().map_or(String::new(), |url| {
        format!(
            "<p>The URL to add:</p><p><code>{}</code></p>",
            html_escape(url)
        )
    });
    let title = format!("Connect {}", setup.app_name);
    let body = format!(
        r#"<h1>Connect {name}</h1>
<p>{summary}</p>
<p>If your admin already did this, continue. Otherwise send them this:</p>
<ol>{steps}</ol>
{allowlist}
<p><a href="{settings_url}" target=_blank rel=noopener>Where to do this</a></p>
<p><a class="btn" href="?proceed=1">Continue to {name}</a></p>"#
    );
    render::bare(&title, &body)
}

/// People reach the connect URL in a browser, so an expired session gets a
/// page saying what to do, and any other failure sends them back to the
/// customer with `status=error` and the reason, so its UI stops waiting.
pub async fn connect_page_error(state: &ConnectionsState, token: &str, error: Error) -> Response {
    if matches!(error, Error::InvalidState) {
        return expired_connect_page();
    }
    // A consent the user reached without pasting the app's API key first
    // (another form went straight on, or a hand-made URL): ask for it.
    if matches!(error, Error::InvalidRequest("api_key_required"))
        && let Ok(Some(setup)) = state.oauth.api_key_setup(token, true).await
    {
        return Html(api_key_page(&setup, None)).into_response();
    }
    tracing::warn!(error = ?error, "connect failed before the vendor's page");
    let (status, Json(body)) = api_error(error);
    match state.oauth.connect_failed(token, &body.error).await {
        Ok(url) => Redirect::to(&url).into_response(),
        Err(_) => (status, Html(connect_failed_page())).into_response(),
    }
}

pub fn expired_connect_page() -> Response {
    (StatusCode::BAD_REQUEST, Html(expired_connect_page_html())).into_response()
}

pub fn connect_failed_page() -> String {
    render::bare(
        "Couldn't connect",
        r#"<h1>Couldn't connect</h1>
<p>Something went wrong on our side or the app's. Close this window and click Connect again in the app you came from.</p>"#,
    )
}

pub fn expired_connect_page_html() -> String {
    render::bare(
        "This link expired",
        r#"<h1>This link expired</h1>
<p>Connect links last 10 minutes. Close this window and click Connect again in the app you came from.</p>
<p>If you already created an app in Slack, keep it. You don't need another one: paste its Client ID and Client Secret into the new page.</p>"#,
    )
}

pub fn installed_page_html() -> String {
    render::bare(
        "Installed",
        r#"<h1>Installed</h1>
<p>Macro Connect is installed. There's nothing else to do on this page.</p>
<p>To use it, connect it from the AI product you work in. You'll pick the account or sub-account again there, and that product's assistant can then work with it for you.</p>
<p>Questions: support@macro.com</p>"#,
    )
}

/// The connect page's form: the user's own app, or their vendor account.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct ConnectForm {
    #[serde(default)]
    client_id: String,
    #[serde(default)]
    client_secret: String,
    #[serde(default)]
    tenant: Option<String>,
    /// Sent with `tenant` by an admin who wants to enter the account's own
    /// client and connection, even when it has one.
    #[serde(default)]
    setup: Option<String>,
    /// The account's own MCP connection, with `client_id` and `client_secret`.
    #[serde(default)]
    connection_url: Option<String>,
    /// The user's own key for an app whose API takes only keys.
    #[serde(default)]
    api_key: Option<String>,
}

#[utoipa::path(post, path = "/v1/connect/{token}", params(("token" = String, Path)), responses((status = 200, description = "A page that goes on to vendor authorization"), (status = 400, description = "Setup page with what's wrong, or the expired-link page")))]
pub async fn save_connect_form(
    State(state): State<ConnectionsState>,
    Path(token): Path<String>,
    Form(form): Form<ConnectForm>,
) -> Response {
    if let Some(api_key) = &form.api_key {
        return save_api_key(&state, &token, api_key).await;
    }
    if let Some(tenant) = &form.tenant {
        return save_tenant(&state, &token, tenant, form.setup.is_some()).await;
    }
    if let Some(connection_url) = &form.connection_url {
        return save_tenant_client(&state, &token, connection_url, &form).await;
    }
    let saved = state
        .oauth
        .save_customer_app(&token, form.client_id.trim(), form.client_secret.trim())
        .await;
    match saved {
        Ok(()) => {}
        Err(Error::InvalidRequest("invalid_customer_app")) => {
            let setup = match state.oauth.customer_app_setup(&token).await {
                Ok(Some(setup)) => setup,
                Ok(None) => return expired_connect_page(),
                Err(error) => return connect_page_error(&state, &token, error).await,
            };
            let page = customer_app_page(
                &setup,
                Some(
                    "That doesn't look like a Client ID and Client Secret. Copy them from the app's Basic Information page.",
                ),
            );
            return (StatusCode::BAD_REQUEST, Html(page)).into_response();
        }
        Err(error) => return connect_page_error(&state, &token, error).await,
    }
    match state.oauth.authorize(&token).await {
        Ok(url) => onward(&url),
        Err(error) => connect_page_error(&state, &token, error).await,
    }
}

/// A submitted connect form's answer: the page that goes on to `url`.
pub fn onward(url: &str) -> Response {
    (
        [(header::REFERRER_POLICY, "no-referrer")],
        Html(render::onward(url)),
    )
        .into_response()
}

pub async fn save_tenant(
    state: &ConnectionsState,
    token: &str,
    tenant: &str,
    setup: bool,
) -> Response {
    match state.oauth.save_tenant(token, tenant).await {
        Ok(()) => {}
        Err(Error::InvalidRequest("invalid_tenant")) => {
            let setup = match state.oauth.tenant_setup(token).await {
                Ok(Some(setup)) => setup,
                Ok(None) => return expired_connect_page(),
                Err(error) => return connect_page_error(state, token, error).await,
            };
            let page = tenant_page(&setup, Some(tenant));
            return (StatusCode::BAD_REQUEST, Html(page)).into_response();
        }
        Err(error) => return connect_page_error(state, token, error).await,
    }
    match state.oauth.tenant_client_setup(token, setup).await {
        Ok(Some(setup)) => return Html(tenant_client_page(&setup, None)).into_response(),
        Ok(None) => {}
        Err(error) => return connect_page_error(state, token, error).await,
    }
    // The admin's steps for the account just chosen: Datadog's own site.
    match state.oauth.required_org_setup(token).await {
        Ok(Some(setup)) => return Html(org_setup_page(&setup)).into_response(),
        Ok(None) => {}
        Err(error) => return connect_page_error(state, token, error).await,
    }
    match state.oauth.authorize(token).await {
        Ok(url) => onward(&url),
        Err(error) => connect_page_error(state, token, error).await,
    }
}

/// Checks and holds the pasted key, then goes on to the vendor's consent.
/// Nothing here logs or shows the key: a refused one is pasted again.
pub async fn save_api_key(state: &ConnectionsState, token: &str, api_key: &str) -> Response {
    let rejected = match state.oauth.save_api_key(token, api_key).await {
        Ok(()) => None,
        Err(Error::InvalidRequest(
            reason @ ("invalid_api_key" | "api_key_refused" | "api_key_unchecked"),
        )) => Some(reason),
        Err(error) => return connect_page_error(state, token, error).await,
    };
    if let Some(reason) = rejected {
        let setup = match state.oauth.api_key_setup(token, true).await {
            Ok(Some(setup)) => setup,
            Ok(None) => return expired_connect_page(),
            Err(error) => return connect_page_error(state, token, error).await,
        };
        let label = html_escape(&setup.label);
        let error = match reason {
            "api_key_refused" => {
                format!("{label} wasn't accepted. Check it and paste it again.")
            }
            "api_key_unchecked" => "Couldn't check the key with the vendor. Try again.".to_owned(),
            _ => match &setup.prefix {
                Some(prefix) => format!(
                    "That isn't a {label}. It starts with <code>{}</code>.",
                    html_escape(prefix)
                ),
                None => format!("That isn't a {label}."),
            },
        };
        let page = api_key_page(&setup, Some(&error));
        return (StatusCode::BAD_REQUEST, Html(page)).into_response();
    }
    match state.oauth.authorize(token).await {
        Ok(url) => onward(&url),
        Err(error) => connect_page_error(state, token, error).await,
    }
}

/// Asks for the user's own key, for an app whose API takes only keys. `error`
/// is HTML, already escaped. The key is never sent back.
pub fn api_key_page(setup: &ApiKeySetup, error: Option<&str>) -> String {
    let name = html_escape(&setup.app_name);
    let label = html_escape(&setup.label);
    let help = html_escape(&setup.help);
    let settings_url = html_escape(&setup.settings_url);
    let error = error.map_or(String::new(), |text| format!("<p class=error>{text}</p>"));
    let title = format!("Connect {}", setup.app_name);
    let body = format!(
        r#"<h1>Connect {name}</h1>
<p>{name}'s API takes a key you create, not a sign-in. {help}</p>
<p><a href="{settings_url}" target=_blank rel=noopener>How to create one</a></p>
{error}
<form method=post>
<label>{label}<input name=api_key type=password autocomplete=off autocapitalize=off spellcheck=false required autofocus></label>
<button>Continue to {name}</button>
</form>"#
    );
    render::bare(&title, &body)
}

pub async fn save_tenant_client(
    state: &ConnectionsState,
    token: &str,
    connection_url: &str,
    form: &ConnectForm,
) -> Response {
    let saved = state
        .oauth
        .save_tenant_client(
            token,
            connection_url,
            form.client_id.trim(),
            form.client_secret.trim(),
        )
        .await;
    match saved {
        Ok(()) => {}
        Err(Error::InvalidRequest("invalid_tenant_client")) => {
            let setup = match state.oauth.tenant_client_setup(token, true).await {
                Ok(Some(setup)) => setup,
                Ok(None) => return expired_connect_page(),
                Err(error) => return connect_page_error(state, token, error).await,
            };
            let page = tenant_client_page(&setup, Some(connection_url));
            return (StatusCode::BAD_REQUEST, Html(page)).into_response();
        }
        Err(error) => return connect_page_error(state, token, error).await,
    }
    match state.oauth.authorize(token).await {
        Ok(url) => onward(&url),
        Err(error) => connect_page_error(state, token, error).await,
    }
}

/// Takes an account's own OAuth client and MCP connection from its admin.
/// `rejected` is the connection URL entered when what came with it wasn't
/// usable. The secret is never sent back.
pub fn tenant_client_page(setup: &TenantClientSetup, rejected: Option<&str>) -> String {
    let name = html_escape(&setup.app_name);
    let summary = html_escape(&setup.setup.summary);
    let mcp_url = html_escape(&setup.mcp_url);
    let steps: String = setup
        .setup
        .steps
        .iter()
        .map(|step| format!("<li>{}</li>", html_escape(step)))
        .collect();
    let allowlist = setup.allowlist_url.as_deref().map_or(String::new(), |url| {
        format!(
            "<p>The redirect URL to give {name}:</p><p><code>{}</code></p>",
            html_escape(url)
        )
    });
    let stored = setup
        .stored_client_id
        .as_deref()
        .map_or(String::new(), |id| {
            format!(
                "<p>This account connects through the client <code>{}</code> today. What you enter here replaces it once you finish signing in.</p>",
                html_escape(id)
            )
        });
    let error = rejected.map_or(String::new(), |_| {
        format!(
            "<p class=error>That didn't look right. The connection URL starts with <code>{mcp_url}/</code> and ends in the connection's id, and the identifier and secret have no spaces.</p>"
        )
    });
    let value = html_escape(rejected.unwrap_or_default());
    let title = format!("Connect {}", setup.app_name);
    let body = format!(
        r#"<h1>Connect {name}</h1>
<p>{summary}</p>
<p>If you aren't an admin, send your admin these steps and connect again once they're done. This page works for 10 minutes.</p>
{stored}
<ol>{steps}</ol>
{allowlist}
<p><a href="{settings_url}" target=_blank rel=noopener>{name}'s instructions</a></p>
{error}
<form method=post>
<label>Connection URL<input name=connection_url value="{value}" placeholder="{mcp_url}/..." autocomplete=off autocapitalize=off spellcheck=false required></label>
<label>Client identifier<input name=client_id autocomplete=off autocapitalize=off spellcheck=false required></label>
<label>Client secret<input name=client_secret type=password autocomplete=off required></label>
<button>Continue to {name}</button>
</form>"#,
        settings_url = html_escape(&setup.setup.settings_url),
    );
    render::bare(&title, &body)
}

/// Asks which vendor account to connect, for an app whose address differs per
/// account. `rejected` is what the user entered when it wasn't one.
pub fn tenant_page(setup: &TenantSetup, rejected: Option<&str>) -> String {
    let name = html_escape(&setup.app_name);
    let label = html_escape(&setup.label);
    let help = html_escape(&setup.help);
    let error = rejected.map_or(String::new(), |_| {
        format!("<p class=error>That isn't a {label}. {help}</p>")
    });
    let value = rejected.or(setup.stored.as_deref()).unwrap_or_default();
    let field = if setup.choices.is_empty() {
        let value = html_escape(value);
        format!(
            r#"<input name=tenant value="{value}" autocomplete=off autocapitalize=off spellcheck=false required autofocus>"#
        )
    } else {
        let options: String = setup
            .choices
            .iter()
            .map(|(choice, choice_label)| {
                let selected = if choice == value { " selected" } else { "" };
                format!(
                    r#"<option value="{}"{selected}>{}</option>"#,
                    html_escape(choice),
                    html_escape(choice_label)
                )
            })
            .collect();
        format!(
            r#"<select name=tenant required autofocus><option value="">Choose one</option>{options}</select>"#
        )
    };
    let byo = if setup.byo {
        format!(
            "<p>Admins: <button name=setup value=1>Set up or replace this account's {name} connection</button></p>"
        )
    } else {
        String::new()
    };
    let title = format!("Connect {}", setup.app_name);
    let body = format!(
        r#"<h1>Connect {name}</h1>
<p>{help}</p>
{error}
<form method=post>
<label>{label}{field}</label>
<button>Continue to {name}</button>
{byo}
</form>"#
    );
    render::bare(&title, &body)
}

/// The setup page. Everything interpolated is ours or validated: the manifest
/// URL is percent-encoded and a stored client ID is digits and a dot.
pub fn customer_app_page(setup: &CustomerAppSetup, error: Option<&str>) -> String {
    let manifest_url = setup.manifest_url.replace('&', "&amp;");
    let error = error.map_or(String::new(), |text| format!("<p class=error>{text}</p>"));
    let (stored, secret_required) = match &setup.stored_client_id {
        Some(id) => (
            format!(
                "<p>Using your app <code>{id}</code>. <button name=use_stored>Continue with it</button></p><p>Or replace it:</p>"
            ),
            "",
        ),
        None => (String::new(), "required"),
    };
    let title = "Connect Slack";
    let body = format!(
        r#"<h1>Connect Slack</h1>
<p>Slack only opens its AI tools to apps that belong to your workspace, so your workspace needs its own small app. It takes a few minutes, and you only do it once. It stays yours: you can delete it in Slack at any time.</p>
<p>Keep this window open. It works for 10 minutes. If Slack says you can't create apps, a workspace admin has to allow it first.</p>
{error}
<form method=post>
{stored}
<ol>
<li><a href="{manifest_url}" target=_blank rel=noopener>Open Slack's new app page</a> and sign in if it asks. Slack warns that the manifest was created by a 3rd party: that's us, and it's expected. Pick your workspace, click Next, then Create and Install.</li>
<li>A new tab asks you to allow the app. Click Allow. That tab closes itself.</li>
<li>Back on Your Apps, reload the page and open the new Macro Connect app. Under App Credentials, copy the Client ID, click Show next to Client Secret and copy that too. Paste both below.</li>
<li>Click Continue to Slack, then Allow once more. This second one connects your account.</li>
</ol>
<label>Client ID<input name=client_id autocomplete=off {secret_required}></label>
<label>Client Secret<input name=client_secret type=password autocomplete=off {secret_required}></label>
<button>Continue to Slack</button>
</form>"#
    );
    render::bare(title, &body)
}
