//! The vendor side of a connect: CIMD client documents and the callback.

use axum::{
    Json,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
};
use serde::Deserialize;

use super::{
    ConnectionsState,
    connect::{connect_failed_page, expired_connect_page, installed_page_html},
};
use crate::domain::oauth::is_client_partition;
use connect_core::{domain::Error, inbound::api_error};

#[derive(Deserialize)]
pub struct CallbackQuery {
    pub state: Option<String>,
    pub code: Option<String>,
    pub error: Option<String>,
    pub iss: Option<String>,
}

#[utoipa::path(get, path = "/v1/oauth/client-metadata.json", responses((status = 200, description = "OAuth client metadata document")))]
pub async fn client_metadata(
    State(state): State<ConnectionsState>,
    headers: axum::http::HeaderMap,
) -> Json<serde_json::Value> {
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok());
    let client_id = state.oauth.client_metadata_url_for_host(host);
    Json(client_metadata_document(&client_id, &client_id))
}

/// A customer's own CIMD client, at an app with a client per customer (a new
/// consent there may end the vendor user's older grants to the same client):
/// the same document, named by its own URL. Stateless; any well-formed
/// partition answers.
#[utoipa::path(get, path = "/v1/oauth/clients/{partition}/client-metadata.json", params(("partition" = String, Path, description = "32 lowercase hex digits")), responses((status = 200, description = "OAuth client metadata document"), (status = 404)))]
pub async fn partition_client_metadata(
    State(state): State<ConnectionsState>,
    Path(partition): Path<String>,
    headers: axum::http::HeaderMap,
) -> Response {
    if !is_client_partition(&partition) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok());
    let client_id = state
        .oauth
        .partition_metadata_url_for_host(host, &partition);
    let shared = state.oauth.client_metadata_url_for_host(host);
    Json(client_metadata_document(&client_id, &shared)).into_response()
}

/// The CIMD document for `client_id`, whose callback is the one beside
/// `shared`, the deployment's own document for the same host.
pub fn client_metadata_document(client_id: &str, shared: &str) -> serde_json::Value {
    serde_json::json!({
        "client_id": client_id,
        "client_name": "Macro Connect",
        "redirect_uris": [shared.replace("/client-metadata.json", "/callback")],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none"
    })
}

/// What a callback answers, decided from its query alone.
#[derive(Debug, PartialEq, Eq)]
pub enum CallbackPage<'a> {
    /// A connect session's callback: the flow decides, by this state.
    Flow(&'a str),
    /// An install started on the vendor's side (a marketplace listing): a
    /// code and no state. No customer or user to bind it to, so the code is
    /// never exchanged, stored, logged, or shown.
    Installed,
    /// No state and nothing installed: some vendors drop `state` when the
    /// user declines, and there is no customer to send them back to.
    Expired,
}

pub fn callback_page(query: &CallbackQuery) -> CallbackPage<'_> {
    match (&query.state, &query.code, &query.error) {
        (Some(state), _, _) => CallbackPage::Flow(state),
        (None, Some(code), None) if !code.is_empty() => CallbackPage::Installed,
        (None, _, _) => CallbackPage::Expired,
    }
}

#[utoipa::path(get, path = "/v1/oauth/callback", responses((status = 200, description = "Installed page, for an install started from the vendor's marketplace"), (status = 303, description = "Return to customer"), (status = 400)))]
pub async fn oauth_callback(
    State(state): State<ConnectionsState>,
    Query(query): Query<CallbackQuery>,
) -> Response {
    let oauth_state = match callback_page(&query) {
        CallbackPage::Flow(oauth_state) => oauth_state,
        CallbackPage::Installed => return Html(installed_page_html()).into_response(),
        CallbackPage::Expired => return expired_connect_page(),
    };
    let result = state
        .oauth
        .callback(
            oauth_state,
            query.code.as_deref(),
            query.error.as_deref(),
            query.iss.as_deref(),
        )
        .await;
    match result {
        Ok((url, _)) => Redirect::to(&url).into_response(),
        Err(Error::InvalidState) => expired_connect_page(),
        Err(error) => {
            tracing::warn!(error = ?error, "OAuth callback failed before the customer's redirect");
            let (status, _) = api_error(error);
            (status, Html(connect_failed_page())).into_response()
        }
    }
}
