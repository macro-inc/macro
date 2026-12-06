//! A customer's own OAuth clients: one per app, used for its users' consents
//! instead of Connect's client.

use axum::{
    Json, Router,
    extract::{Extension, Path, State},
    http::StatusCode,
    routing::get,
};
use connect_client::wire::{CustomerClient, ErrorResponse, SetCustomerClientRequest};
use uuid::Uuid;

use crate::inbound::ConnectionsState;
use connect_core::inbound::api_error;

type ApiResult<T> = Result<Json<T>, (StatusCode, Json<ErrorResponse>)>;

/// Routes under the customer key: `/v1/account/clients`.
pub fn routes() -> Router<ConnectionsState> {
    Router::new()
        .route("/v1/account/clients", get(list_clients))
        .route(
            "/v1/account/clients/{app_id}",
            axum::routing::put(set_client).delete(delete_client),
        )
}

#[utoipa::path(put, path = "/v1/account/clients/{app_id}", params(("app_id" = String, Path)), request_body = SetCustomerClientRequest, responses((status = 200, body = CustomerClient), (status = 400, body = ErrorResponse, description = "invalid_client"), (status = 404, body = ErrorResponse, description = "not_found"), (status = 409, body = ErrorResponse, description = "client_not_supported")), security(("customer_key" = [])))]
pub async fn set_client(
    State(state): State<ConnectionsState>,
    Extension(customer_id): Extension<Uuid>,
    Path(app_id): Path<String>,
    Json(request): Json<SetCustomerClientRequest>,
) -> ApiResult<CustomerClient> {
    let created_at = state
        .oauth
        .register_customer_client(
            customer_id,
            &app_id,
            &request.client_id,
            &request.client_secret,
        )
        .await
        .map_err(api_error)?;
    Ok(Json(CustomerClient {
        redirect_uri: state.oauth.callback_url(&app_id),
        app_id,
        client_id: request.client_id,
        created_at,
    }))
}

#[utoipa::path(get, path = "/v1/account/clients", responses((status = 200, body = [CustomerClient]), (status = 401)), security(("customer_key" = [])))]
pub async fn list_clients(
    State(state): State<ConnectionsState>,
    Extension(customer_id): Extension<Uuid>,
) -> ApiResult<Vec<CustomerClient>> {
    let clients = state
        .oauth
        .list_customer_clients(customer_id)
        .await
        .map_err(api_error)?
        .into_iter()
        .map(|(app_id, client_id, created_at)| CustomerClient {
            redirect_uri: state.oauth.callback_url(&app_id),
            app_id,
            client_id,
            created_at,
        })
        .collect();
    Ok(Json(clients))
}

#[utoipa::path(delete, path = "/v1/account/clients/{app_id}", params(("app_id" = String, Path)), responses((status = 204), (status = 404, body = ErrorResponse, description = "not_found")), security(("customer_key" = [])))]
pub async fn delete_client(
    State(state): State<ConnectionsState>,
    Extension(customer_id): Extension<Uuid>,
    Path(app_id): Path<String>,
) -> Result<StatusCode, (StatusCode, Json<ErrorResponse>)> {
    state
        .oauth
        .delete_customer_client(customer_id, &app_id)
        .await
        .map_err(api_error)?;
    Ok(StatusCode::NO_CONTENT)
}
