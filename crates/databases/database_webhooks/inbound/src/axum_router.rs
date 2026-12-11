//! Axum router for database webhooks, mounted beside the databases router at
//! `/databases`. Managing a database's webhooks takes edit access to it;
//! calling one takes only its token, which the URL carries.

#[cfg(test)]
mod test;

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{FromRef, Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{delete, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use databases_types::{DatabaseId, RowId, TableId};
use entity_access_core::models::EditAccessLevel;
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::DatabaseAccessLevelExtractor;
use model_error_response::ErrorResponse;
use serde::{Deserialize, Serialize};
use utoipa::OpenApi;
use uuid::Uuid;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};

use database_webhooks_core::models::{
    CreatedWebhook, DatabaseWebhook, DatabaseWebhookError, Delivery, PayloadProblem, WebhookId,
};
use database_webhooks_core::ports::DatabaseWebhooksService;

/// Router state for the webhooks endpoints.
pub struct DatabaseWebhooksRouterState<Service, EntityAccess, Authorization> {
    service: Arc<Service>,
    entity_access_service: Arc<EntityAccess>,
    authorization_state: MacroAuthorizationState<Authorization>,
}

impl<Service, EntityAccess, Authorization> Clone
    for DatabaseWebhooksRouterState<Service, EntityAccess, Authorization>
{
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            entity_access_service: self.entity_access_service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Service, EntityAccess, Authorization>
    DatabaseWebhooksRouterState<Service, EntityAccess, Authorization>
{
    /// Router state from the webhooks service, entity access and
    /// authorization.
    pub fn new(
        service: Arc<Service>,
        entity_access_service: Arc<EntityAccess>,
        authorization_state: MacroAuthorizationState<Authorization>,
    ) -> Self {
        Self {
            service,
            entity_access_service,
            authorization_state,
        }
    }
}

impl<Service, EntityAccess, Authorization>
    FromRef<DatabaseWebhooksRouterState<Service, EntityAccess, Authorization>>
    for Arc<EntityAccess>
{
    fn from_ref(state: &DatabaseWebhooksRouterState<Service, EntityAccess, Authorization>) -> Self {
        state.entity_access_service.clone()
    }
}

impl<Service, EntityAccess, Authorization>
    FromRef<DatabaseWebhooksRouterState<Service, EntityAccess, Authorization>>
    for MacroAuthorizationState<Authorization>
{
    fn from_ref(state: &DatabaseWebhooksRouterState<Service, EntityAccess, Authorization>) -> Self {
        state.authorization_state.clone()
    }
}

/// Build the webhooks router, merged into the one mounted at `/databases`.
pub fn database_webhooks_router<Service, EntityAccess, Authorization, RouterState>(
    state: DatabaseWebhooksRouterState<Service, EntityAccess, Authorization>,
) -> Router<RouterState>
where
    Service: DatabaseWebhooksService,
    EntityAccess: EntityAccessService,
    Authorization: MacroAuthorizationService,
    RouterState: Send + Sync + 'static,
{
    let people_only = axum::middleware::from_fn_with_state(
        state.authorization_state.clone(),
        refuse_programs::<Authorization>,
    );
    Router::new()
        // Static segments win over `/{id}`, so this never reads as a database.
        .route(
            "/webhooks/{token}",
            post(deliver_handler::<Service, EntityAccess, Authorization>),
        )
        .route(
            "/{id}/webhooks",
            post(create_webhook_handler::<Service, EntityAccess, Authorization>)
                .layer(people_only)
                .get(list_webhooks_handler::<Service, EntityAccess, Authorization>),
        )
        .route(
            "/{id}/webhooks/{webhook_id}",
            delete(delete_webhook_handler::<Service, EntityAccess, Authorization>),
        )
        .with_state(state)
}

/// A webhook's URL is a lasting secret that writes rows as its creator, so
/// an agent's program (a credential signed for an agent or a routine run, or
/// the code-mode header) must not mint one it could return to the model, nor
/// a bot acting for the user. A credential that does not verify is rejected
/// here, so a failed check cannot let the request through.
async fn refuse_programs<Authorization: MacroAuthorizationService>(
    State(authorization): State<MacroAuthorizationState<Authorization>>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::extract::FromRequestParts as _;
    let (mut parts, body) = request.into_parts();
    let principal = match macro_authorization_inbound::OptionalMacroAuthorizationExtractor::<
        Authorization,
        macro_authorization_inbound::AnyPrincipal,
    >::from_request_parts(&mut parts, &authorization)
    .await
    {
        Ok(extractor) => extractor.authorization,
        Err(rejection) => return rejection.into_response(),
    };
    // A manager's key is refused for the same reason: the URL would keep
    // writing as the account after the manager's access is revoked.
    if let Some(principal) = &principal
        && let Err(refusal) =
            macro_authorization_inbound::refuse_account_manager_principal(principal)
    {
        tracing::warn!("refused creating a database webhook to an account manager");
        return refusal.into_response();
    }
    let program = match &principal {
        Some(macro_authorization_core::models::MacroAuthorization::User(user)) => {
            macro_authorization_inbound::is_program_run(user.attribution(), &parts.headers)
        }
        Some(macro_authorization_core::models::MacroAuthorization::Bot(_)) => true,
        _ => parts
            .headers
            .contains_key(macro_authorization_inbound::CODE_EXECUTION_HEADER),
    };
    if program {
        tracing::warn!("refused creating a database webhook to a program");
        return (
            StatusCode::FORBIDDEN,
            Json(ErrorResponse {
                message: "An agent's program cannot create a database webhook: its URL is a lasting secret. Tell the user to create one in the database's settings in Macro.".into(),
            }),
        )
            .into_response();
    }
    next.run(axum::extract::Request::from_parts(parts, body))
        .await
}

/// A webhook of a database. Its token is never shown again after creation.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseWebhookResponse {
    /// Identifier.
    pub id: Uuid,
    /// The database.
    #[schema(value_type = Uuid)]
    pub database_id: DatabaseId,
    /// The table its calls insert rows into.
    #[schema(value_type = Uuid)]
    pub table_id: TableId,
    /// Who created it; its calls write with their access.
    pub created_by: String,
    /// The token's first characters, to tell webhooks apart.
    pub token_prefix: String,
    /// Creation time.
    pub created_at: DateTime<Utc>,
}

impl From<DatabaseWebhook> for DatabaseWebhookResponse {
    fn from(webhook: DatabaseWebhook) -> Self {
        Self {
            id: webhook.id,
            database_id: webhook.database_id,
            table_id: webhook.table_id,
            created_by: webhook.created_by,
            token_prefix: webhook.token_prefix,
            created_at: webhook.created_at,
        }
    }
}

/// Which table a new webhook inserts rows into.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateDatabaseWebhookRequest {
    /// A table of the database.
    #[schema(value_type = Uuid)]
    pub table_id: TableId,
}

/// A new webhook, with the token its URL carries. The token is shown only
/// here.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreatedDatabaseWebhookResponse {
    /// The webhook.
    pub webhook: DatabaseWebhookResponse,
    /// The secret: `POST /databases/webhooks/{token}` inserts rows.
    pub token: String,
}

impl From<CreatedWebhook> for CreatedDatabaseWebhookResponse {
    fn from(created: CreatedWebhook) -> Self {
        Self {
            webhook: created.webhook.into(),
            token: created.token,
        }
    }
}

/// A database's webhooks.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListDatabaseWebhooksResponse {
    /// Oldest first.
    pub webhooks: Vec<DatabaseWebhookResponse>,
}

/// The rows a webhook call inserted.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseWebhookDeliveryResponse {
    /// The database.
    #[schema(value_type = Uuid)]
    pub database_id: DatabaseId,
    /// The table.
    #[schema(value_type = Uuid)]
    pub table_id: TableId,
    /// The new rows, in the order the payload sent them.
    #[schema(value_type = Vec<Uuid>)]
    pub rows: Vec<RowId>,
}

impl From<Delivery> for DatabaseWebhookDeliveryResponse {
    fn from(delivery: Delivery) -> Self {
        Self {
            database_id: delivery.database_id,
            table_id: delivery.table_id,
            rows: delivery.rows,
        }
    }
}

/// One thing wrong with a webhook payload.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseWebhookPayloadProblem {
    /// The row's index, when the payload is an array of rows.
    #[schema(required = true)]
    pub row: Option<usize>,
    /// The key at fault, when one is.
    #[schema(required = true)]
    pub field: Option<String>,
    /// What is wrong.
    pub message: String,
}

impl From<PayloadProblem> for DatabaseWebhookPayloadProblem {
    fn from(problem: PayloadProblem) -> Self {
        Self {
            row: problem.row,
            field: problem.field,
            message: problem.message,
        }
    }
}

/// Why a payload was refused. Nothing was written.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct InvalidDatabaseWebhookPayloadResponse {
    /// A summary.
    pub message: String,
    /// Every problem found.
    pub problems: Vec<DatabaseWebhookPayloadProblem>,
}

/// HTTP response mapping for database webhook use-case errors.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct DatabaseWebhookApiError(#[from] DatabaseWebhookError);

impl IntoResponse for DatabaseWebhookApiError {
    fn into_response(self) -> axum::response::Response {
        let (status, message) = match self.0 {
            DatabaseWebhookError::InvalidPayload(problems) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(InvalidDatabaseWebhookPayloadResponse {
                        message: "the payload does not fit the table; nothing was written"
                            .to_string(),
                        problems: problems.into_iter().map(Into::into).collect(),
                    }),
                )
                    .into_response();
            }
            DatabaseWebhookError::Database(error) => {
                return databases_inbound::axum_router::DatabaseApiError::from(error)
                    .into_response();
            }
            DatabaseWebhookError::NotFound => (StatusCode::NOT_FOUND, "not found".to_string()),
            DatabaseWebhookError::Forbidden(reason) => (StatusCode::FORBIDDEN, reason.to_string()),
            DatabaseWebhookError::Repository(ref report) => {
                tracing::error!(error = ?report, "database webhooks internal server error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal server error".to_string(),
                )
            }
        };
        (
            status,
            Json(ErrorResponse {
                message: message.into(),
            }),
        )
            .into_response()
    }
}

/// Create a webhook: a secret URL whose calls insert rows into one of the
/// database's tables, writing with the creator's access.
#[utoipa::path(
    post,
    tag = "databases",
    operation_id = "create_database_webhook",
    path = "/databases/{id}/webhooks",
    params(("id" = Uuid, Path, description = "Database id")),
    request_body = CreateDatabaseWebhookRequest,
    responses(
        (status = 201, body = CreatedDatabaseWebhookResponse),
        (status = 401, description = "Missing or invalid credentials", body = ErrorResponse),
        (status = 403, description = "No edit access to the database", body = ErrorResponse),
        (status = 404, description = "No such table in the database", body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn create_webhook_handler<Service, EntityAccess, Authorization>(
    access: DatabaseAccessLevelExtractor<EditAccessLevel, EntityAccess, Authorization>,
    State(state): State<DatabaseWebhooksRouterState<Service, EntityAccess, Authorization>>,
    Json(request): Json<CreateDatabaseWebhookRequest>,
) -> Result<(StatusCode, Json<CreatedDatabaseWebhookResponse>), DatabaseWebhookApiError>
where
    Service: DatabaseWebhooksService,
    EntityAccess: EntityAccessService,
    Authorization: MacroAuthorizationService,
{
    let created = state
        .service
        .create_webhook(access.entity_access_receipt, request.table_id)
        .await?;
    Ok((StatusCode::CREATED, Json(created.into())))
}

/// The database's webhooks.
#[utoipa::path(
    get,
    tag = "databases",
    operation_id = "list_database_webhooks",
    path = "/databases/{id}/webhooks",
    params(("id" = Uuid, Path, description = "Database id")),
    responses(
        (status = 200, body = ListDatabaseWebhooksResponse),
        (status = 401, description = "Missing or invalid credentials", body = ErrorResponse),
        (status = 403, description = "No edit access to the database", body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn list_webhooks_handler<Service, EntityAccess, Authorization>(
    access: DatabaseAccessLevelExtractor<EditAccessLevel, EntityAccess, Authorization>,
    State(state): State<DatabaseWebhooksRouterState<Service, EntityAccess, Authorization>>,
) -> Result<Json<ListDatabaseWebhooksResponse>, DatabaseWebhookApiError>
where
    Service: DatabaseWebhooksService,
    EntityAccess: EntityAccessService,
    Authorization: MacroAuthorizationService,
{
    let webhooks = state
        .service
        .list_webhooks(access.entity_access_receipt)
        .await?;
    Ok(Json(ListDatabaseWebhooksResponse {
        webhooks: webhooks.into_iter().map(Into::into).collect(),
    }))
}

/// Delete a webhook; its URL stops working.
#[utoipa::path(
    delete,
    tag = "databases",
    operation_id = "delete_database_webhook",
    path = "/databases/{id}/webhooks/{webhook_id}",
    params(
        ("id" = Uuid, Path, description = "Database id"),
        ("webhook_id" = Uuid, Path, description = "Webhook id"),
    ),
    responses(
        (status = 204),
        (status = 401, description = "Missing or invalid credentials", body = ErrorResponse),
        (status = 403, description = "No edit access to the database", body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn delete_webhook_handler<Service, EntityAccess, Authorization>(
    access: DatabaseAccessLevelExtractor<EditAccessLevel, EntityAccess, Authorization>,
    State(state): State<DatabaseWebhooksRouterState<Service, EntityAccess, Authorization>>,
    Path(path): Path<(Uuid, WebhookId)>,
) -> Result<StatusCode, DatabaseWebhookApiError>
where
    Service: DatabaseWebhooksService,
    EntityAccess: EntityAccessService,
    Authorization: MacroAuthorizationService,
{
    state
        .service
        .delete_webhook(access.entity_access_receipt, path.1)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Insert rows through a webhook. The body is a JSON object, one row, or
/// an array of up to 100 objects, one row each. Keys name columns by name
/// (ignoring case) or id; `null` leaves a cell empty. Values may be loose:
/// `"45"` for a number, `"true"` for a checkbox, a label or labels for a
/// select, `2026-10-09` for a date. Nothing is written unless every row fits.
#[utoipa::path(
    post,
    tag = "databases",
    operation_id = "deliver_database_webhook",
    path = "/databases/webhooks/{token}",
    params(("token" = String, Path, description = "The webhook's secret token")),
    request_body(content = serde_json::Value, description = "A row, or an array of rows"),
    responses(
        (status = 201, body = DatabaseWebhookDeliveryResponse),
        (status = 400, description = "The payload does not fit the table; nothing was written", body = InvalidDatabaseWebhookPayloadResponse),
        (status = 403, description = "The webhook's creator can no longer edit the database", body = ErrorResponse),
        (status = 404, description = "No such webhook", body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn deliver_handler<Service, EntityAccess, Authorization>(
    State(state): State<DatabaseWebhooksRouterState<Service, EntityAccess, Authorization>>,
    Path(token): Path<String>,
    body: Bytes,
) -> Result<(StatusCode, Json<DatabaseWebhookDeliveryResponse>), DatabaseWebhookApiError>
where
    Service: DatabaseWebhooksService,
{
    // Senders differ in the content type they claim, so any body that
    // parses as JSON is taken.
    let payload: serde_json::Value = serde_json::from_slice(&body).map_err(|error| {
        DatabaseWebhookError::InvalidPayload(vec![PayloadProblem {
            row: None,
            field: None,
            message: format!("the body is not JSON: {error}"),
        }])
    })?;
    let delivery = state.service.deliver(&token, &payload).await?;
    Ok((StatusCode::CREATED, Json(delivery.into())))
}

/// The webhooks endpoints and their schemas, for the host's OpenAPI
/// document.
#[derive(OpenApi)]
#[openapi(
    paths(
        create_webhook_handler,
        list_webhooks_handler,
        delete_webhook_handler,
        deliver_handler,
    ),
    components(schemas(
        CreateDatabaseWebhookRequest,
        CreatedDatabaseWebhookResponse,
        DatabaseWebhookResponse,
        ListDatabaseWebhooksResponse,
        DatabaseWebhookDeliveryResponse,
        InvalidDatabaseWebhookPayloadResponse,
        DatabaseWebhookPayloadProblem,
    ))
)]
pub struct DatabaseWebhooksApi;
