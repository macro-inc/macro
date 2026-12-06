//! The connect flow's pages: starting a session, the setup forms a user
//! fills in before the vendor's consent, and where the flow ends.

use axum::{
    Form, Json,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
};
use connect_client::wire::{ConnectSessionRequest, ConnectSessionResponse, ErrorResponse};
use serde::Deserialize;

use super::{ConnectionsState, customer::CustomerId};
use crate::domain::oauth::{ConnectFailure, ConnectStep, ConnectSubmission};
use connect_core::{domain::Error, inbound::api_error};
use connect_site::render;

mod pages;

use pages::{CUSTOMER_APP_REJECTED, api_key_rejection_message};
pub use pages::{
    api_key_page, connect_failed_page, customer_app_page, expired_connect_page_html,
    installed_page_html, org_setup_page, tenant_client_page, tenant_page,
};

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
    CustomerId(customer_id): CustomerId,
    Json(request): Json<ConnectSessionRequest>,
) -> Result<Json<ConnectSessionResponse>, (StatusCode, Json<ErrorResponse>)> {
    // The user is in the body, where `meter` doesn't look: the service
    // counts them.
    let session = state
        .oauth
        .start_session(
            state.customers.as_ref(),
            customer_id,
            request.external_user_id,
            request.app_id,
            request.redirect_url,
        )
        .await
        .map_err(api_error)?;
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
    match state
        .oauth
        .connect_page(&token, query.proceed.is_some())
        .await
    {
        Ok(ConnectStep::Vendor(url)) => Redirect::to(&url).into_response(),
        Ok(step) => step_page(step),
        Err(error) => connect_page_error(&state, &token, error).await,
    }
}

#[derive(Deserialize)]
pub struct ConnectQuery {
    proceed: Option<String>,
}

/// People reach the connect URL in a browser, so an expired session gets a
/// page saying what to do, and any other failure sends them back to the
/// customer with `status=error` and the reason, so its UI stops waiting.
pub async fn connect_page_error(state: &ConnectionsState, token: &str, error: Error) -> Response {
    match state.oauth.connect_failure(token, error).await {
        ConnectFailure::Expired => expired_connect_page(),
        ConnectFailure::AskApiKey(setup) => Html(api_key_page(&setup, None)).into_response(),
        ConnectFailure::Report(error) => {
            let (status, Json(body)) = api_error(error);
            match state.oauth.connect_failed(token, &body.error).await {
                Ok(url) => Redirect::to(&url).into_response(),
                Err(_) => (status, Html(connect_failed_page())).into_response(),
            }
        }
    }
}

/// A setup step's page: 200, or 400 with what was refused. A vendor step
/// isn't a page; each handler answers it its own way.
fn step_page(step: ConnectStep) -> Response {
    match step {
        ConnectStep::Vendor(url) => onward(&url),
        ConnectStep::Expired => expired_connect_page(),
        ConnectStep::CustomerApp {
            setup,
            rejected: false,
        } => Html(customer_app_page(&setup, None)).into_response(),
        ConnectStep::CustomerApp {
            setup,
            rejected: true,
        } => rejected_page(customer_app_page(&setup, Some(CUSTOMER_APP_REJECTED))),
        ConnectStep::Tenant { setup, rejected } => match rejected {
            None => Html(tenant_page(&setup, None)).into_response(),
            Some(tenant) => rejected_page(tenant_page(&setup, Some(&tenant))),
        },
        ConnectStep::TenantClient { setup, rejected } => match rejected {
            None => Html(tenant_client_page(&setup, None)).into_response(),
            Some(url) => rejected_page(tenant_client_page(&setup, Some(&url))),
        },
        ConnectStep::ApiKey { setup, rejected } => match rejected {
            None => Html(api_key_page(&setup, None)).into_response(),
            Some(rejection) => {
                let error = api_key_rejection_message(&setup, rejection);
                rejected_page(api_key_page(&setup, Some(&error)))
            }
        },
        ConnectStep::OrgSetup(setup) => Html(org_setup_page(&setup)).into_response(),
    }
}

fn rejected_page(page: String) -> Response {
    (StatusCode::BAD_REQUEST, Html(page)).into_response()
}

pub fn expired_connect_page() -> Response {
    (StatusCode::BAD_REQUEST, Html(expired_connect_page_html())).into_response()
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
    match state
        .oauth
        .submit_connect_form(&token, form.into_submission())
        .await
    {
        Ok(step) => step_page(step),
        Err(error) => connect_page_error(&state, &token, error).await,
    }
}

impl ConnectForm {
    /// Which form was sent: an API key, then a vendor account, then an
    /// account's own connection, else the user's own app.
    fn into_submission(self) -> ConnectSubmission {
        if let Some(api_key) = self.api_key {
            return ConnectSubmission::ApiKey(api_key);
        }
        if let Some(tenant) = self.tenant {
            return ConnectSubmission::Tenant {
                tenant,
                setup: self.setup.is_some(),
            };
        }
        if let Some(connection_url) = self.connection_url {
            return ConnectSubmission::TenantClient {
                connection_url,
                client_id: self.client_id.trim().to_owned(),
                client_secret: self.client_secret.trim().to_owned(),
            };
        }
        ConnectSubmission::CustomerApp {
            client_id: self.client_id.trim().to_owned(),
            client_secret: self.client_secret.trim().to_owned(),
        }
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
