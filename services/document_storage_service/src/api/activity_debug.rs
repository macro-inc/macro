//! Local-debug-only activity inspection using ordinary entity and payload authorization.

use std::{num::NonZeroU32, sync::Arc};

use activity::{
    domain::{
        events::ActivityWireRow,
        inspector::{ActivityInspectionError, ActivityInspector},
    },
    outbound::pg_activity_repo::PgActivityRepo,
};
use axum::{
    Json, Router,
    extract::{FromRef, State},
    http::StatusCode,
    routing::post,
};
use chrono::{DateTime, Utc};
use entity_access::{
    domain::models::ViewAccessLevel, inbound::axum_extractors::EntityBodyAccessLevelExtractor,
};
use macro_authorization::MacroAuthorizationState;
use model_entity::EntityType;
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

use super::context::{ApiContext, AuthorizationService, EntityAccessService};

#[derive(Clone)]
struct ActivityDebugState {
    inspector: Arc<ActivityInspector<PgActivityRepo>>,
    access: Arc<EntityAccessService>,
    authorization: MacroAuthorizationState<AuthorizationService>,
}

impl FromRef<ActivityDebugState> for Arc<EntityAccessService> {
    fn from_ref(state: &ActivityDebugState) -> Self {
        state.access.clone()
    }
}

impl FromRef<ActivityDebugState> for MacroAuthorizationState<AuthorizationService> {
    fn from_ref(state: &ActivityDebugState) -> Self {
        state.authorization.clone()
    }
}

/// Compose local diagnostics with primary-backed authorization and storage.
pub(crate) fn router(context: &ApiContext) -> Router<ApiContext> {
    let payloads = Arc::new(properties::PropertiesActivityPayloadVisibility::new(
        context.properties_service.clone(),
        context.entity_access_service.clone(),
    ));
    let state = ActivityDebugState {
        inspector: Arc::new(ActivityInspector::new(
            PgActivityRepo::new(context.db.clone()),
            payloads,
        )),
        access: context.entity_access_service.clone(),
        authorization: context.authorization_state.clone(),
    };
    Router::new()
        .route("/debug/activity", post(inspect_activity))
        .with_state(state)
}

/// Stable raw-row boundary, preserved even when a page contains no visible rows.
#[derive(Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActivityDebugCursor {
    occurred_at: DateTime<Utc>,
    id: Uuid,
}

/// One authorized entity and an optional continuation from its previous page.
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InspectActivityRequest {
    #[schema(value_type = String)]
    entity_type: EntityType,
    entity_id: String,
    cursor: Option<ActivityDebugCursor>,
    #[schema(minimum = 1, maximum = 100)]
    limit: Option<u32>,
}

/// Stored activity columns after current property/reference authorization.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InspectActivityResponse {
    records: Vec<ActivityWireRow>,
    next_cursor: Option<ActivityDebugCursor>,
}

#[utoipa::path(
    post,
    path = "/debug/activity",
    operation_id = "inspect_activity",
    request_body = InspectActivityRequest,
    responses((status = 200, body = InspectActivityResponse), (status = 400), (status = 401), (status = 403), (status = 500)),
    tag = "debug"
)]
#[tracing::instrument(name = "activity.debug_request", skip_all, fields(entity_id = %request.inner.entity_id, entity_type = %request.inner.entity_type))]
async fn inspect_activity(
    State(state): State<ActivityDebugState>,
    request: EntityBodyAccessLevelExtractor<
        ViewAccessLevel,
        EntityAccessService,
        InspectActivityRequest,
        AuthorizationService,
    >,
) -> Result<Json<InspectActivityResponse>, StatusCode> {
    let input = request.inner;
    let limit = NonZeroU32::new(input.limit.unwrap_or(25)).ok_or(StatusCode::BAD_REQUEST)?;
    let page = state
        .inspector
        .read(
            request.entity_access_receipt,
            input.cursor.map(|cursor| (cursor.occurred_at, cursor.id)),
            limit,
        )
        .await
        .map_err(|error| match error {
            ActivityInspectionError::MissingViewer => StatusCode::UNAUTHORIZED,
            ActivityInspectionError::UnsupportedEntityType
            | ActivityInspectionError::InvalidLimit => StatusCode::BAD_REQUEST,
            error @ ActivityInspectionError::Unavailable(_) => {
                tracing::error!(?error, "activity inspection failed");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        })?;
    Ok(Json(InspectActivityResponse {
        records: page.records.into_iter().map(Into::into).collect(),
        next_cursor: page
            .next
            .map(|(occurred_at, id)| ActivityDebugCursor { occurred_at, id }),
    }))
}

/// Local diagnostics are absent from release routes and release OpenAPI.
#[derive(OpenApi)]
#[openapi(
    paths(inspect_activity),
    components(schemas(
        InspectActivityRequest,
        InspectActivityResponse,
        ActivityDebugCursor,
        ActivityWireRow
    ))
)]
pub(crate) struct ActivityDebugApi;
