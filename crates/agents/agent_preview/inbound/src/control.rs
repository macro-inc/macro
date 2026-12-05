use crate::http::Refusal;
use agent_preview_core::{Launch, Preview, PreviewService};
use axum::{
    Json, Router,
    extract::{FromRef, State},
    http::StatusCode,
    routing::{get, post},
};
use std::sync::Arc;
use {
    entity_access_core::models::EditAccessLevel, entity_access_core::models::ViewAccessLevel,
    entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::AgentSessionAccessLevelExtractor,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};

/// State shared by Macro control routes and the standard authorization extractors.
pub struct ControlState<Access, Auth> {
    service: PreviewService,
    access: Arc<Access>,
    auth: MacroAuthorizationState<Auth>,
}
impl<Access, Auth> ControlState<Access, Auth> {
    /// Compose service and existing Macro authentication/entity-access implementations.
    pub fn new(
        service: PreviewService,
        access: Arc<Access>,
        auth: MacroAuthorizationState<Auth>,
    ) -> Self {
        Self {
            service,
            access,
            auth,
        }
    }
}
impl<Access, Auth> Clone for ControlState<Access, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            access: self.access.clone(),
            auth: self.auth.clone(),
        }
    }
}
impl<Access, Auth> FromRef<ControlState<Access, Auth>> for Arc<Access> {
    fn from_ref(state: &ControlState<Access, Auth>) -> Self {
        state.access.clone()
    }
}
impl<Access, Auth> FromRef<ControlState<Access, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &ControlState<Access, Auth>) -> Self {
        state.auth.clone()
    }
}
/// Shared session preview, including offline state when its SSH owner disappears.
#[derive(serde::Serialize)]
pub struct PreviewSnapshot {
    /// Current lease, or no preview.
    pub preview: Option<Preview>,
}

/// Control endpoints; mount under `/preview` on Macro's authenticated API gateway.
pub fn router<Access: EntityAccessService, Auth: MacroAuthorizationService>(
    state: ControlState<Access, Auth>,
) -> Router {
    Router::new()
        .route(
            "/agent-sessions/{session_id}",
            get(read::<Access, Auth>).delete(stop::<Access, Auth>),
        )
        .route(
            "/agent-sessions/{session_id}/open",
            post(open::<Access, Auth>),
        )
        .with_state(state)
}
async fn read<Access: EntityAccessService, Auth: MacroAuthorizationService>(
    State(state): State<ControlState<Access, Auth>>,
    receipt: AgentSessionAccessLevelExtractor<ViewAccessLevel, Access, Auth>,
) -> Result<Json<PreviewSnapshot>, Refusal> {
    state
        .service
        .get(receipt.entity_access_receipt)
        .await
        .map(|preview| Json(PreviewSnapshot { preview }))
        .map_err(Refusal)
}
async fn open<Access: EntityAccessService, Auth: MacroAuthorizationService>(
    State(state): State<ControlState<Access, Auth>>,
    receipt: AgentSessionAccessLevelExtractor<ViewAccessLevel, Access, Auth>,
) -> Result<Json<Launch>, Refusal> {
    state
        .service
        .launch(receipt.entity_access_receipt)
        .await
        .map(Json)
        .map_err(Refusal)
}
async fn stop<Access: EntityAccessService, Auth: MacroAuthorizationService>(
    State(state): State<ControlState<Access, Auth>>,
    receipt: AgentSessionAccessLevelExtractor<EditAccessLevel, Access, Auth>,
) -> Result<StatusCode, Refusal> {
    state.service.stop(receipt.entity_access_receipt).await?;
    Ok(StatusCode::NO_CONTENT)
}
