//! A customer's connections and users, deleting one, and token export.

use axum::{
    Json,
    extract::{Extension, Path, Query, State},
    http::StatusCode,
};
use connect_client::wire::{
    AppConnectionsSummary, Connection, ConnectionStatus, ConnectionsPage, ConnectionsSummary,
    DeleteResponse, ErrorResponse, ListedConnection, ListedUser, TokenResponse, UsersPage,
};
use connect_registry::{Access, App};
use serde::Deserialize;

use super::ConnectionsState;
use crate::domain::{self, ConnectionStatus as DomainConnectionStatus};
use connect_core::{domain::Error, inbound::api_error};

/// A listed connection's `access`, as the wire spells it. An app gone from
/// the catalog serves nothing.
pub fn connection_access(
    apps: &[App],
    app_id: &str,
    scopes: &[String],
    leg: &domain::ApiLeg,
) -> Vec<String> {
    apps.iter()
        .find(|app| app.id.as_str() == app_id)
        .map(|app| {
            domain::oauth::connection_access(app, scopes, leg)
                .into_iter()
                .map(|access| match access {
                    Access::Mcp => "mcp".to_owned(),
                    Access::Api => "api".to_owned(),
                })
                .collect()
        })
        .unwrap_or_default()
}

#[utoipa::path(get, path = "/v1/users/{external_user_id}/connections", params(("external_user_id" = String, Path)), responses((status = 200, body = [Connection]), (status = 401)), security(("customer_key" = [])))]
pub async fn list_connections(
    State(state): State<ConnectionsState>,
    Extension(customer_id): Extension<uuid::Uuid>,
    Path(user_id): Path<String>,
) -> Result<Json<Vec<Connection>>, (StatusCode, Json<ErrorResponse>)> {
    state
        .connections
        .list(customer_id, &user_id)
        .await
        .map(|connections| {
            Json(
                connections
                    .into_iter()
                    .map(|connection| Connection {
                        access: connection_access(
                            state.apps,
                            &connection.app_id,
                            &connection.scopes,
                            &connection.api_leg,
                        ),
                        status: match connection.status {
                            DomainConnectionStatus::Active => ConnectionStatus::Active,
                            DomainConnectionStatus::NeedsReauth => ConnectionStatus::NeedsReauth,
                        },
                        scopes: connection.scopes,
                        created_at: connection.created_at,
                        app_id: connection.app_id,
                        reauth_reason: connection.reauth_reason,
                    })
                    .collect(),
            )
        })
        .map_err(api_error)
}

#[derive(Deserialize)]
pub struct CustomerConnectionsQuery {
    limit: Option<u16>,
    cursor: Option<String>,
    app_id: Option<String>,
    status: Option<String>,
}

#[utoipa::path(get, path = "/v1/connections", params(("limit" = Option<u16>, Query, description = "Page size, default 100, maximum 500"), ("cursor" = Option<String>, Query, description = "Opaque next_cursor from the prior page"), ("app_id" = Option<String>, Query), ("status" = Option<String>, Query, description = "active or needs_reauth")), responses((status = 200, body = ConnectionsPage), (status = 400, body = ErrorResponse, description = "invalid_limit, invalid_cursor, invalid_app_id, or invalid_status"), (status = 401)), security(("customer_key" = [])))]
pub async fn list_customer_connections(
    State(state): State<ConnectionsState>,
    Extension(customer_id): Extension<uuid::Uuid>,
    Query(query): Query<CustomerConnectionsQuery>,
) -> Result<Json<ConnectionsPage>, (StatusCode, Json<ErrorResponse>)> {
    let page = state
        .connections
        .list_customer_connections(
            customer_id,
            domain::ConnectionsFilter {
                limit: query.limit,
                cursor: query.cursor,
                app_id: query.app_id,
                status: query.status,
            },
        )
        .await
        .map_err(api_error)?;
    Ok(Json(ConnectionsPage {
        items: page
            .items
            .into_iter()
            .map(|item| ListedConnection {
                access: connection_access(state.apps, &item.app_id, &item.scopes, &item.api_leg),
                external_user_id: item.external_user_id,
                app_id: item.app_id,
                status: match item.status {
                    DomainConnectionStatus::Active => ConnectionStatus::Active,
                    DomainConnectionStatus::NeedsReauth => ConnectionStatus::NeedsReauth,
                },
                scopes: item.scopes,
                created_at: item.created_at,
                updated_at: item.updated_at,
                access_token_expires_at: item.access_token_expires_at,
                reauth_reason: item.reauth_reason,
            })
            .collect(),
        next_cursor: page.next_cursor,
    }))
}

#[utoipa::path(get, path = "/v1/users", params(("limit" = Option<u16>, Query, description = "Users per page, default 100, maximum 500"), ("cursor" = Option<String>, Query, description = "Opaque next_cursor from the prior page"), ("app_id" = Option<String>, Query), ("status" = Option<String>, Query, description = "active or needs_reauth")), responses((status = 200, body = UsersPage), (status = 400, body = ErrorResponse, description = "invalid_limit, invalid_cursor, invalid_app_id, or invalid_status"), (status = 401)), security(("customer_key" = [])))]
pub async fn list_users(
    State(state): State<ConnectionsState>,
    Extension(customer_id): Extension<uuid::Uuid>,
    Query(query): Query<CustomerConnectionsQuery>,
) -> Result<Json<UsersPage>, (StatusCode, Json<ErrorResponse>)> {
    let page = state
        .connections
        .list_users(
            customer_id,
            domain::ConnectionsFilter {
                limit: query.limit,
                cursor: query.cursor,
                app_id: query.app_id,
                status: query.status,
            },
        )
        .await
        .map_err(api_error)?;
    Ok(Json(UsersPage {
        items: page
            .items
            .into_iter()
            .map(|user| ListedUser {
                external_user_id: user.external_user_id,
                first_connected_at: user.first_connected_at,
                connections: user
                    .connections
                    .into_iter()
                    .map(|item| ListedConnection {
                        access: connection_access(
                            state.apps,
                            &item.app_id,
                            &item.scopes,
                            &item.api_leg,
                        ),
                        external_user_id: item.external_user_id,
                        app_id: item.app_id,
                        status: match item.status {
                            DomainConnectionStatus::Active => ConnectionStatus::Active,
                            DomainConnectionStatus::NeedsReauth => ConnectionStatus::NeedsReauth,
                        },
                        scopes: item.scopes,
                        created_at: item.created_at,
                        updated_at: item.updated_at,
                        access_token_expires_at: item.access_token_expires_at,
                        reauth_reason: item.reauth_reason,
                    })
                    .collect(),
            })
            .collect(),
        next_cursor: page.next_cursor,
    }))
}

#[utoipa::path(get, path = "/v1/connections/summary", responses((status = 200, body = ConnectionsSummary), (status = 401)), security(("customer_key" = [])))]
pub async fn connections_summary(
    State(state): State<ConnectionsState>,
    Extension(customer_id): Extension<uuid::Uuid>,
) -> Result<Json<ConnectionsSummary>, (StatusCode, Json<ErrorResponse>)> {
    let summary = state
        .connections
        .connections_summary(customer_id)
        .await
        .map_err(api_error)?;
    Ok(Json(ConnectionsSummary {
        users: summary.users,
        connections: summary.connections,
        needs_reauth: summary.needs_reauth,
        apps: summary
            .apps
            .into_iter()
            .map(|app| AppConnectionsSummary {
                app_id: app.app_id,
                active: app.active,
                needs_reauth: app.needs_reauth,
            })
            .collect(),
    }))
}

#[utoipa::path(delete, path = "/v1/users/{external_user_id}/connections/{app_id}", params(("external_user_id" = String, Path), ("app_id" = String, Path)), responses((status = 200, body = DeleteResponse, description = "Deleted; says whether the vendor revoked the grant too"), (status = 401), (status = 404)), security(("customer_key" = [])))]
pub async fn delete_connection(
    State(state): State<ConnectionsState>,
    Extension(customer_id): Extension<uuid::Uuid>,
    Path((user_id, app_id)): Path<(String, String)>,
) -> Result<Json<DeleteResponse>, (StatusCode, Json<ErrorResponse>)> {
    match state
        .oauth
        .disconnect(customer_id, &user_id, &app_id)
        .await
        .map_err(api_error)?
    {
        Some(disconnected) => Ok(Json(DeleteResponse {
            vendor_grant_revoked: disconnected.vendor_grant_revoked,
        })),
        None => Err(api_error(Error::NotFound)),
    }
}

#[utoipa::path(get, path = "/v1/users/{external_user_id}/connections/{app_id}/token", params(("external_user_id" = String, Path), ("app_id" = String, Path)), responses((status = 200, body = TokenResponse), (status = 401), (status = 404), (status = 409, body = ErrorResponse, description = "Token expired; reauthorization required")), security(("customer_key" = [])))]
pub async fn export_token(
    State(state): State<ConnectionsState>,
    Extension(customer_id): Extension<uuid::Uuid>,
    Path((user_id, app_id)): Path<(String, String)>,
) -> Result<Json<TokenResponse>, (StatusCode, Json<ErrorResponse>)> {
    let mut grant = state
        .oauth
        .export(customer_id, &user_id, &app_id)
        .await
        .map_err(api_error)?;
    Ok(Json(TokenResponse {
        access_token: std::mem::take(&mut grant.access_token),
        expires_at: grant.expires_at,
    }))
}
