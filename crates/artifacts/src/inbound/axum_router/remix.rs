//! Remixing an artifact: a new one, owned by the caller, from the current
//! version of one they can open.

use super::*;
use crate::domain::models::RemixArtifact;

/// `POST /artifacts/{document_id}/remix`.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemixArtifactRequest {
    /// The new artifact's name; "<name> remix" when omitted.
    #[serde(default)]
    pub name: Option<String>,
}

/// Remix an artifact: a new one the caller owns, link sharing off, whose
/// version 1 is the current version's files and declarations. Its own
/// database, when the original keeps one, is an empty copy of that one's
/// structure. Approvals, data, consents and sharing stay with the original.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/remix",
    operation_id = "remix_artifact",
    params(("document_id" = String, Path, description = "The artifact to remix")),
    request_body = RemixArtifactRequest,
    responses(
        (status = 201, body = ArtifactResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn remix_artifact_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    CreationPrincipalExtractor { principal, .. }: CreationPrincipalExtractor<Auth>,
    access: DocumentAccessExtractor<ViewAccessLevel, Svc, Auth>,
    Json(request): Json<RemixArtifactRequest>,
) -> Result<(StatusCode, Json<ArtifactResponse>), ArtifactError>
where
    T: ArtifactsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    L: RateLimitService + Clone,
{
    let artifact = state
        .service
        .remix(
            &access.entity_access_receipt,
            &principal,
            RemixArtifact {
                name: request.name,
                origin_session: agent_correlation::context::current_session(),
            },
            Utc::now(),
        )
        .await?;
    Ok((StatusCode::CREATED, Json(artifact.into())))
}
