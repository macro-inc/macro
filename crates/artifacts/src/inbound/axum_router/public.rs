//! An artifact's public link: the visitor's view and reports, which take no
//! credential; the owner's "View as visitor"; the team switch that allows
//! public links; and the team admins' queue of reports.

use std::time::Duration;

use entity_access::domain::models::{AdminTeamRole, MemberTeamRole};
use entity_access::inbound::axum_extractors::MacroUserTeamExtractorV2;
use ip_extractor::ClientIp;
use models_permissions::share_permission::access_level::OwnerAccessLevel;
use rate_limit::{RateLimitConfig, RateLimitKey, RateLimitService};

use super::*;
use crate::domain::models::{OpenReport, ReportDecision, TeamArtifactSettings, VisitorView};

/// How often one address may open one public page. The frame renews its
/// token every few minutes, so this leaves room for reloads and tabs.
const VISITS: RateLimitConfig = RateLimitConfig {
    max_count: 120,
    window: Duration::from_secs(10 * 60),
};

/// How many shared reads one address may read from one public page. A page
/// may show several and refresh them, so this only stops a page that loops.
pub const SHARED_READS: RateLimitConfig = RateLimitConfig {
    max_count: 600,
    window: Duration::from_secs(10 * 60),
};

/// How many reports one address may send about one page.
const REPORTS: RateLimitConfig = RateLimitConfig {
    max_count: 5,
    window: Duration::from_secs(60 * 60),
};

/// `POST /artifacts/{document_id}/public` and
/// `POST /artifacts/{document_id}/visitor-preview`.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct VisitorViewRequest {
    /// The scene to open; `index.html` when omitted. A visitor always gets
    /// the current version.
    #[serde(default)]
    pub scene: Option<String>,
}

/// What the public page shows: the artifact's name, and the frame for its
/// current version with a content token that names nobody.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactVisitorViewResponse {
    /// The artifact's name.
    pub name: String,
    /// The frame, the page and the token, as for a signed-in viewer.
    #[serde(flatten)]
    pub view: ArtifactViewResponse,
}

impl From<VisitorView> for ArtifactVisitorViewResponse {
    fn from(visitor: VisitorView) -> Self {
        Self {
            name: visitor.name,
            view: visitor.view.into(),
        }
    }
}

/// `POST /artifacts/{document_id}/reports`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReportArtifactRequest {
    /// What is wrong with the page, in 1 to 2000 characters.
    pub reason: String,
}

/// A team's artifact settings.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactTeamSettings {
    /// Whether an artifact a member owns may be shared with anyone who has
    /// the link. Off by default; turning it off stops every public page the
    /// team's members own.
    pub public_links_enabled: bool,
}

impl From<TeamArtifactSettings> for ArtifactTeamSettings {
    fn from(settings: TeamArtifactSettings) -> Self {
        Self {
            public_links_enabled: settings.public_links_enabled,
        }
    }
}

/// An open report of a public page.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactReportResponse {
    /// The report.
    pub id: uuid::Uuid,
    /// The artifact reported.
    pub document_id: String,
    /// The artifact's name.
    pub name: String,
    /// The version the visitor was shown.
    pub version: VersionNumber,
    /// What the visitor said is wrong.
    pub reason: String,
    /// When it was made.
    pub created_at: DateTime<Utc>,
}

impl From<OpenReport> for ArtifactReportResponse {
    fn from(report: OpenReport) -> Self {
        Self {
            id: report.id,
            document_id: report.document_id,
            name: report.name,
            version: report.version,
            reason: report.reason,
            created_at: report.created_at,
        }
    }
}

/// `GET /artifacts/reports`.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactReportsResponse {
    /// Open reports of pages the team's members own, newest first.
    pub reports: Vec<ArtifactReportResponse>,
}

/// What a team admin decides about an artifact's open reports.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactReportDecision {
    /// Turn the artifact's link off, so its public page stops serving.
    TakeDown,
    /// Keep the page.
    Dismiss,
}

/// `POST /artifacts/reports/{document_id}/review`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReviewArtifactReportsRequest {
    /// Take the page down or keep it. Either closes its open reports.
    pub decision: ArtifactReportDecision,
}

/// The visitor's view of a public page: its current version, with a content
/// token that names nobody, while its link is public and the owner's team
/// allows public links. Everyone gets this view here, signed in or not;
/// nothing on the page runs as them. Anything else is 404.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/public",
    operation_id = "view_public_artifact",
    params(("document_id" = String, Path, description = "The artifact document")),
    request_body = VisitorViewRequest,
    responses(
        (status = 200, body = ArtifactVisitorViewResponse),
        (status = 404, body = ErrorResponse),
        (status = 429, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn public_view_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    Path(document_id): Path<String>,
    address: ClientIp,
    Json(request): Json<VisitorViewRequest>,
) -> Result<Json<ArtifactVisitorViewResponse>, ArtifactError>
where
    T: ArtifactsApi,
    L: RateLimitService + Clone,
{
    spend(
        &state.limiter,
        RateLimitKey::builder(&"artifact-public-visits")
            .append(&document_id)
            .append(&address.origin_ip())
            .finish(),
        VISITS,
    )
    .await?;
    let visitor = state
        .service
        .visitor_view(&document_id, request.scene, Utc::now())
        .await?;
    Ok(Json(visitor.into()))
}

/// "View as visitor": the page as a visitor on its public link gets it,
/// for its owner, whether or not the link is on yet.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/visitor-preview",
    operation_id = "preview_artifact_as_visitor",
    params(("document_id" = String, Path, description = "The artifact document")),
    request_body = VisitorViewRequest,
    responses(
        (status = 200, body = ArtifactVisitorViewResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn visitor_preview_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    access: DocumentAccessExtractor<OwnerAccessLevel, Svc, Auth>,
    Json(request): Json<VisitorViewRequest>,
) -> Result<Json<ArtifactVisitorViewResponse>, ArtifactError>
where
    T: ArtifactsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    L: RateLimitService + Clone,
{
    let visitor = state
        .service
        .preview_visitor_view(&access.entity_access_receipt, request.scene, Utc::now())
        .await?;
    Ok(Json(visitor.into()))
}

/// "Report this page": a visitor's report of a public page, for the owner's
/// team admins to review. Only a page that serves can be reported.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/{document_id}/reports",
    operation_id = "report_artifact",
    params(("document_id" = String, Path, description = "The artifact document")),
    request_body = ReportArtifactRequest,
    responses(
        (status = 204),
        (status = 400, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 429, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn report_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    Path(document_id): Path<String>,
    address: ClientIp,
    Json(request): Json<ReportArtifactRequest>,
) -> Result<StatusCode, ArtifactError>
where
    T: ArtifactsApi,
    L: RateLimitService + Clone,
{
    spend(
        &state.limiter,
        RateLimitKey::builder(&"artifact-reports")
            .append(&document_id)
            .append(&address.origin_ip())
            .finish(),
        REPORTS,
    )
    .await?;
    state.service.report(&document_id, request.reason).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The caller's team's artifact settings. Any member may read them.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/team-settings",
    operation_id = "get_artifact_team_settings",
    responses(
        (status = 200, body = ArtifactTeamSettings),
        (status = 401, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn get_team_settings_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    access: MacroUserTeamExtractorV2<MemberTeamRole, Svc, Auth>,
) -> Result<Json<ArtifactTeamSettings>, ArtifactError>
where
    T: ArtifactsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    L: RateLimitService + Clone,
{
    let settings = state
        .service
        .team_settings(&access.entity_access_receipt)
        .await?;
    Ok(Json(settings.into()))
}

/// Change the caller's team's artifact settings. Team admins and owners
/// only. Turning public links off stops every public page the team's
/// members own.
#[utoipa::path(
    tag = "artifacts",
    put,
    path = "/artifacts/team-settings",
    operation_id = "put_artifact_team_settings",
    request_body = ArtifactTeamSettings,
    responses(
        (status = 200, body = ArtifactTeamSettings),
        (status = 401, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn put_team_settings_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    access: MacroUserTeamExtractorV2<AdminTeamRole, Svc, Auth>,
    Json(request): Json<ArtifactTeamSettings>,
) -> Result<Json<ArtifactTeamSettings>, ArtifactError>
where
    T: ArtifactsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    L: RateLimitService + Clone,
{
    let settings = state
        .service
        .update_team_settings(
            &access.entity_access_receipt,
            TeamArtifactSettings {
                public_links_enabled: request.public_links_enabled,
            },
        )
        .await?;
    Ok(Json(settings.into()))
}

/// Open reports of public pages the caller's team's members own. Team
/// admins and owners only.
#[utoipa::path(
    tag = "artifacts",
    get,
    path = "/artifacts/reports",
    operation_id = "list_artifact_reports",
    responses(
        (status = 200, body = ArtifactReportsResponse),
        (status = 401, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn list_reports_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    access: MacroUserTeamExtractorV2<AdminTeamRole, Svc, Auth>,
) -> Result<Json<ArtifactReportsResponse>, ArtifactError>
where
    T: ArtifactsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    L: RateLimitService + Clone,
{
    let reports = state
        .service
        .open_reports(&access.entity_access_receipt)
        .await?;
    Ok(Json(ArtifactReportsResponse {
        reports: reports.into_iter().map(Into::into).collect(),
    }))
}

/// Take a reported page down, turning its link off, or keep it; either
/// closes its open reports. Team admins and owners of the owner's team only.
#[utoipa::path(
    tag = "artifacts",
    post,
    path = "/artifacts/reports/{document_id}/review",
    operation_id = "review_artifact_reports",
    params(("document_id" = String, Path, description = "The artifact document")),
    request_body = ReviewArtifactReportsRequest,
    responses(
        (status = 204),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn review_reports_handler<T, D, Svc, Auth, L>(
    State(state): State<ArtifactsRouterState<T, D, Svc, Auth, L>>,
    Path(document_id): Path<String>,
    access: MacroUserTeamExtractorV2<AdminTeamRole, Svc, Auth>,
    Json(request): Json<ReviewArtifactReportsRequest>,
) -> Result<StatusCode, ArtifactError>
where
    T: ArtifactsApi,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    L: RateLimitService + Clone,
{
    let decision = match request.decision {
        ArtifactReportDecision::TakeDown => ReportDecision::TakeDown,
        ArtifactReportDecision::Dismiss => ReportDecision::Dismiss,
    };
    state
        .service
        .review_reports(&access.entity_access_receipt, &document_id, decision)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
