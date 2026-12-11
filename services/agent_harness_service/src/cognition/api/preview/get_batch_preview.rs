use crate::cognition::api::context::{DcsAuthorizationService, DcsEntityAccessService};
use anyhow::Result;
use axum::extract::{Json, State};
use axum::{extract, http::StatusCode};
use entity_access_core::models::{AccessError, EntityType};
use entity_access_core::ports::EntityAccessService;
use entity_access_core::preview::{
    MAX_PREVIEW_IDS, PreviewCandidate, PreviewViewer, viewable_preview_ids,
};
use entity_access_inbound::preview::preview_viewer;
use model_owner::Owner;
use serde::{Deserialize, Serialize};
use shared_types::chat::preview::{ChatPreview, ChatPreviewV2, WithChatId};
use sqlx::PgPool;
use std::collections::HashSet;
use std::sync::Arc;
use utoipa::ToSchema;
use {
    macro_authorization_inbound::OptionalMacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternalService,
};

#[cfg(test)]
mod test;

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct GetBatchPreviewRequest {
    pub chat_ids: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct GetBatchPreviewResponse {
    pub previews: Vec<ChatPreview>,
}

// A preview describes only a chat the caller may read: its owner, a user it is
// shared with, anyone when it is public by link, or an internal service. Other
// chats come back as `no_access`, and a caller with no credential is never told
// which ids exist.
#[utoipa::path(
        post,
        path = "/preview",
        operation_id = "get_batch_preview",
        responses(
            (status = 200, body=GetBatchPreviewResponse),
            (status = 400, body=String, description = "chat_ids exceeds MAX_PREVIEW_IDS"),
            (status = 401, body=String),
            (status = 500, body=String),
        )
    )]
#[tracing::instrument(skip(db, access, user, req), fields(chat_count = req.chat_ids.len()))]
pub async fn handler(
    State(db): State<PgPool>,
    State(access): State<Arc<DcsEntityAccessService>>,
    // Anonymous access is allowed, but supplied invalid/expired credentials
    // are still rejected with a 401 (matches the pre-migration behavior of
    // the router-wide auth layer).
    user: OptionalMacroAuthorizationExtractor<DcsAuthorizationService, UserOrInternalService>,
    req: extract::Json<GetBatchPreviewRequest>,
) -> Result<(StatusCode, Json<GetBatchPreviewResponse>), (StatusCode, String)> {
    if req.chat_ids.len() > MAX_PREVIEW_IDS {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("chat_ids exceeds maximum batch size of {MAX_PREVIEW_IDS}"),
        ));
    }

    // Ensure the chat ids are unique to prevent duplicate work
    let unique_chat_ids: HashSet<String> = req.chat_ids.iter().cloned().collect();
    let chat_ids: Vec<String> = unique_chat_ids.into_iter().collect();

    let viewer = preview_viewer(user.authorization.as_ref());
    let viewer_id = match viewer {
        PreviewViewer::User(user_id) => Some(user_id),
        PreviewViewer::Internal | PreviewViewer::Anonymous => None,
    };

    let chat_preview_results =
        macro_db_client::chat::preview::batch_get_document_preview_v2(&db, &chat_ids, viewer_id)
            .await
            .map_err(|e| {
                tracing::error!(error = %e,  "unable to get batch preview");
                preview_failed()
            })?;

    let result = chat_previews(access.as_ref(), viewer, chat_preview_results)
        .await
        .map_err(|error| {
            tracing::error!(error = ?error, "unable to check chat preview access");
            preview_failed()
        })?;

    Ok((
        StatusCode::OK,
        Json(GetBatchPreviewResponse { previews: result }),
    ))
}

fn preview_failed() -> (StatusCode, String) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "unable to get chat previews".to_string(),
    )
}

/// Each looked-up chat's preview, as `viewer` may see it.
async fn chat_previews<S: EntityAccessService>(
    access: &S,
    viewer: PreviewViewer<'_>,
    chats: Vec<ChatPreviewV2>,
) -> Result<Vec<ChatPreview>, AccessError> {
    let viewable = {
        let candidates: Vec<PreviewCandidate<'_>> = chats
            .iter()
            .filter_map(|chat| match chat {
                ChatPreviewV2::Found(data) => Some(PreviewCandidate {
                    entity_id: &data.chat_id,
                    owner: Owner::from_principal_str(&data.owner).ok(),
                }),
                ChatPreviewV2::DoesNotExist(_) => None,
            })
            .collect();
        viewable_preview_ids(access, viewer, EntityType::Chat, &candidates).await?
    };
    let sees_missing = viewer.sees_missing_items();

    Ok(chats
        .into_iter()
        .map(|chat| match chat {
            ChatPreviewV2::Found(data) if viewable.contains(&data.chat_id) => {
                ChatPreview::Access(data)
            }
            ChatPreviewV2::Found(data) => ChatPreview::NoAccess(WithChatId {
                chat_id: data.chat_id,
            }),
            ChatPreviewV2::DoesNotExist(missing) if sees_missing => {
                ChatPreview::DoesNotExist(missing)
            }
            ChatPreviewV2::DoesNotExist(missing) => ChatPreview::NoAccess(missing),
        })
        .collect())
}
