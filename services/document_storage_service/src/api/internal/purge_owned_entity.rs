//! The owner-checked permanent delete that team deletion calls once per
//! entity it removes.
//!
//! DSS owns documents, chats, and projects. Agent sessions and scheduled
//! actions belong to the agent harness and scheduled-action services, so this
//! route refuses them instead of deleting rows those services own. Human-owned
//! External chats use their dedicated detach lifecycle and never team cleanup.

#[cfg(test)]
mod test;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
};
use uuid::Uuid;
use {
    entity_registry_core::OwnedPurgeOutcome, entity_registry_core::Owner,
    entity_registry_core::PurgeOwnedEntity, entity_registry_core::RegisteredEntityType,
};
use {
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
};

use crate::api::context::AuthorizationService;
use crate::service::owned_purge::{OwnedPurgeState, PurgeError};

/// Path of the route under `/internal`.
pub(super) const ROUTE: &str = "/owned/{entity_type}/{entity_id}";

#[derive(Debug, serde::Deserialize)]
pub(super) struct OwnerQuery {
    owner: Owner,
}

/// `DELETE /internal/owned/{entity_type}/{entity_id}?owner=<principal>`.
///
/// 204 once the entity is gone, including when it already was. 409 when it
/// exists under another owner, and nothing was deleted. 400 for a kind DSS
/// does not own. 500 when the owning service failed. The purge converges, so
/// the caller retries.
#[tracing::instrument(skip(state, _auth, owner), fields(owner.kind = ?owner.owner_type()))]
pub(super) async fn handler<D, C, P>(
    State(state): State<OwnedPurgeState<D, C, P>>,
    _auth: MacroAuthorizationExtractor<AuthorizationService, InternalOnly>,
    Path((entity_type, entity_id)): Path<(RegisteredEntityType, Uuid)>,
    Query(OwnerQuery { owner }): Query<OwnerQuery>,
) -> StatusCode
where
    D: PurgeOwnedEntity + 'static,
    C: PurgeOwnedEntity + 'static,
    P: PurgeOwnedEntity + 'static,
{
    match state.purge(entity_type, entity_id, &owner).await {
        Ok(OwnedPurgeOutcome::Purged) => StatusCode::NO_CONTENT,
        Ok(OwnedPurgeOutcome::OwnedElsewhere) => StatusCode::CONFLICT,
        Err(PurgeError::Unsupported) => StatusCode::BAD_REQUEST,
        Err(PurgeError::Failed) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}
