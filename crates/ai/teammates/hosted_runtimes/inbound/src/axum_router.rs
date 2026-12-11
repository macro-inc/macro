//! HTTP routes for computers: team routes (members read, admins buy and
//! manage).

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use macro_user_id::user_id::MacroUserIdStr;
use model_error_response::ErrorResponse;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use {
    entity_access_core::models::AdminTeamRole, entity_access_core::models::EntityAccessAuth,
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::MemberTeamRole,
    entity_access_core::models::RequiredPermission, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::MacroUserTeamExtractorV2,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};

use hosted_runtimes_core::ids::ComputerId;
use hosted_runtimes_core::models::{
    ComputerOffer, ComputerStatus, Purchase, PurchaseKey, PurchaseRefusalCode, PurchaseRequest,
};
use hosted_runtimes_core::ports::{
    ComputerRepo, FleetAttachmentSource, PaidPlan, PaidPlanError, UsageHistory,
};
use hosted_runtimes_core::service::{Clock, ComputerError, ComputerService};
use hosted_runtimes_core::usage::ComputerUsage;

/// Router state: the computer service plus what team access checks need.
pub struct ComputerRouterState<Repo, Plan, Time, EntityAccess, Auth, Attachment> {
    /// Computer use cases.
    pub service: Arc<ComputerService<Repo, Plan, Time, Attachment>>,
    /// Team access receipt provider.
    pub entity_access_service: Arc<EntityAccess>,
    /// Authentication services for route extractors.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<Repo, Plan, Time, EntityAccess, Auth, Attachment> Clone
    for ComputerRouterState<Repo, Plan, Time, EntityAccess, Auth, Attachment>
{
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            entity_access_service: self.entity_access_service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Repo, Plan, Time, EntityAccess, Auth, Attachment>
    FromRef<ComputerRouterState<Repo, Plan, Time, EntityAccess, Auth, Attachment>>
    for Arc<EntityAccess>
{
    fn from_ref(
        state: &ComputerRouterState<Repo, Plan, Time, EntityAccess, Auth, Attachment>,
    ) -> Self {
        state.entity_access_service.clone()
    }
}

impl<Repo, Plan, Time, EntityAccess, Auth, Attachment>
    FromRef<ComputerRouterState<Repo, Plan, Time, EntityAccess, Auth, Attachment>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(
        state: &ComputerRouterState<Repo, Plan, Time, EntityAccess, Auth, Attachment>,
    ) -> Self {
        state.authorization_state.clone()
    }
}

/// Re-authenticates the caller and refuses an account manager's credential
/// (403). The team extractor keeps only its receipt, so buying a computer
/// (it adds to what the team pays) and destroying one (it can't be undone)
/// take this as an extra argument.
type NotAccountManagerExtractor<Auth> = macro_authorization_inbound::MacroAuthorizationExtractor<
    Auth,
    macro_authorization_inbound::NotAccountManager<macro_authorization_inbound::AnyPrincipal>,
>;

/// Team routes, to merge at the service root.
pub fn team_router<Repo, Plan, Time, EntityAccess, Auth, Attachment, S>(
    state: ComputerRouterState<Repo, Plan, Time, EntityAccess, Auth, Attachment>,
) -> Router<S>
where
    Repo: ComputerRepo + UsageHistory,
    Plan: PaidPlan,
    Time: Clock,
    EntityAccess: EntityAccessService,
    Auth: MacroAuthorizationService,
    Attachment: FleetAttachmentSource,
    S: Send + Sync + 'static,
{
    Router::new()
        .route(
            "/team/computers",
            get(list::<Repo, Plan, Time, EntityAccess, Auth, Attachment>)
                .post(purchase::<Repo, Plan, Time, EntityAccess, Auth, Attachment>),
        )
        .route(
            "/team/computers/usage",
            get(usage::<Repo, Plan, Time, EntityAccess, Auth, Attachment>),
        )
        .route(
            "/team/computers/offer",
            get(offer::<Repo, Plan, Time, EntityAccess, Auth, Attachment>),
        )
        .route(
            "/team/computers/rollout",
            get(rollout::<Repo, Plan, Time, EntityAccess, Auth, Attachment>),
        )
        .route(
            "/team/computers/{computer_id}/power",
            post(power::<Repo, Plan, Time, EntityAccess, Auth, Attachment>),
        )
        .route(
            "/team/computers/{computer_id}/retry",
            post(retry::<Repo, Plan, Time, EntityAccess, Auth, Attachment>),
        )
        .route(
            "/team/computers/{computer_id}/setup-complete",
            post(complete_setup::<Repo, Plan, Time, EntityAccess, Auth, Attachment>),
        )
        .route(
            "/team/computers/{computer_id}/release",
            post(release::<Repo, Plan, Time, EntityAccess, Auth, Attachment>),
        )
        .with_state(state)
}

fn team_id<T: RequiredPermission>(
    receipt: &EntityAccessReceipt<T>,
) -> Result<Uuid, ComputersHttpError> {
    Uuid::parse_str(&receipt.entity().entity_id)
        .map_err(|_| ComputersHttpError(ComputerError::BadRequest("invalid team".to_owned())))
}

fn user_id<T: RequiredPermission>(
    receipt: &EntityAccessReceipt<T>,
) -> Result<MacroUserIdStr<'static>, ComputersHttpError> {
    match receipt.auth() {
        EntityAccessAuth::Authenticated(user_id) => Ok(user_id.clone()),
        _ => Err(ComputersHttpError(ComputerError::BadRequest(
            "computers are managed by signed-in team members".to_owned(),
        ))),
    }
}

/// The team's computers, oldest first.
#[utoipa::path(
    get,
    path = "/team/computers",
    operation_id = "list_team_computers",
    responses(
        (status = 200, body = Vec<ComputerStatus>),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn list<
    Repo: ComputerRepo,
    Plan: PaidPlan,
    Time: Clock,
    EntityAccess: EntityAccessService,
    Auth: MacroAuthorizationService,
    Attachment: FleetAttachmentSource,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, EntityAccess, Auth>,
    State(state): State<ComputerRouterState<Repo, Plan, Time, EntityAccess, Auth, Attachment>>,
) -> Result<Json<Vec<ComputerStatus>>, ComputersHttpError> {
    let team_id = team_id(&access.entity_access_receipt)?;
    Ok(Json(state.service.list(team_id).await?))
}

/// Each of the team's computers' CPU and memory over the last day, in the
/// list's order.
#[utoipa::path(
    get,
    path = "/team/computers/usage",
    operation_id = "list_team_computer_usage",
    responses(
        (status = 200, body = Vec<ComputerUsage>),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn usage<
    Repo: ComputerRepo + UsageHistory,
    Plan: PaidPlan,
    Time: Clock,
    EntityAccess: EntityAccessService,
    Auth: MacroAuthorizationService,
    Attachment: FleetAttachmentSource,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, EntityAccess, Auth>,
    State(state): State<ComputerRouterState<Repo, Plan, Time, EntityAccess, Auth, Attachment>>,
) -> Result<Json<Vec<ComputerUsage>>, ComputersHttpError> {
    let team_id = team_id(&access.entity_access_receipt)?;
    Ok(Json(state.service.usage(team_id).await?))
}

/// The computer on sale, with its specs and availability. Refused for a
/// team on a trial.
#[utoipa::path(
    get,
    path = "/team/computers/offer",
    operation_id = "get_team_computer_offer",
    responses(
        (status = 200, body = ComputerOffer),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 422, body = ErrorResponse),
        (status = 502, body = ErrorResponse),
        (status = 503, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn offer<
    Repo: ComputerRepo,
    Plan: PaidPlan,
    Time: Clock,
    EntityAccess: EntityAccessService,
    Auth: MacroAuthorizationService,
    Attachment: FleetAttachmentSource,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, EntityAccess, Auth>,
    State(state): State<ComputerRouterState<Repo, Plan, Time, EntityAccess, Auth, Attachment>>,
) -> Result<Json<ComputerOffer>, ComputersHttpError> {
    let receipt = &access.entity_access_receipt;
    Ok(Json(
        state
            .service
            .offer_for(team_id(receipt)?, user_id(receipt)?)
            .await?,
    ))
}

/// Whether computers are rolled out to the caller.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ComputerRollout {
    /// The computer UI and purchases are on for this user.
    pub enabled: bool,
}

/// Whether the caller sees computers: the same rollout check purchases and
/// offers make, so the web never shows computers the backend would refuse.
#[utoipa::path(
    get,
    path = "/team/computers/rollout",
    operation_id = "get_team_computer_rollout",
    responses((status = 200, body = ComputerRollout)),
)]
#[tracing::instrument(skip_all, err)]
pub async fn rollout<
    Repo: ComputerRepo,
    Plan: PaidPlan,
    Time: Clock,
    EntityAccess: EntityAccessService,
    Auth: MacroAuthorizationService,
    Attachment: FleetAttachmentSource,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, EntityAccess, Auth>,
    State(state): State<ComputerRouterState<Repo, Plan, Time, EntityAccess, Auth, Attachment>>,
) -> Result<Json<ComputerRollout>, ComputersHttpError> {
    let user = user_id(&access.entity_access_receipt)?;
    Ok(Json(ComputerRollout {
        enabled: state.service.rollout_enabled(&user).await,
    }))
}

/// Body of a team purchase.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PurchaseBody {
    /// The client's key for this purchase: one per Buy dialog, sent again
    /// when the purchase is retried, so a retry never buys twice.
    #[schema(value_type = String)]
    pub purchase_key: PurchaseKey,
    /// Display name.
    pub name: Option<String>,
}

/// Where a purchase stands when its request returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PurchaseState {
    /// The computer exists and is being set up (200).
    Ready,
    /// Reserved but not made yet (202): the computer shows as `purchasing`
    /// until it is.
    Confirming,
}

/// Answer of a purchase.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Purchased {
    /// Computer this operation addresses.
    #[schema(value_type = Uuid)]
    pub computer_id: ComputerId,
    /// Whether the computer exists yet.
    pub state: PurchaseState,
}

impl IntoResponse for Purchased {
    fn into_response(self) -> Response {
        let status = match self.state {
            PurchaseState::Ready => StatusCode::OK,
            PurchaseState::Confirming => StatusCode::ACCEPTED,
        };
        (status, Json(self)).into_response()
    }
}

impl From<Purchase> for Purchased {
    fn from(purchase: Purchase) -> Self {
        Self {
            computer_id: purchase.computer_id(),
            state: match purchase {
                Purchase::Ready(_) => PurchaseState::Ready,
                Purchase::Confirming(_) => PurchaseState::Confirming,
            },
        }
    }
}

/// Buy a computer for the team. Computers are free, for teams on a paid
/// plan. 202 means it is reserved and being made.
#[utoipa::path(
    post,
    path = "/team/computers",
    operation_id = "purchase_team_computer",
    request_body = PurchaseBody,
    responses(
        (status = 200, body = Purchased),
        (status = 202, body = Purchased),
        (status = 403, body = ErrorResponse),
        (status = 409, body = ErrorResponse),
        (status = 422, body = ErrorResponse, description = "The team has no subscription"),
        (status = 503, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn purchase<
    Repo: ComputerRepo,
    Plan: PaidPlan,
    Time: Clock,
    EntityAccess: EntityAccessService,
    Auth: MacroAuthorizationService,
    Attachment: FleetAttachmentSource,
>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, EntityAccess, Auth>,
    _holder: NotAccountManagerExtractor<Auth>,
    State(state): State<ComputerRouterState<Repo, Plan, Time, EntityAccess, Auth, Attachment>>,
    Json(body): Json<PurchaseBody>,
) -> Result<Purchased, ComputersHttpError> {
    let receipt = &access.entity_access_receipt;
    let purchase = state
        .service
        .purchase_for_team(PurchaseRequest {
            purchase_key: body.purchase_key,
            team_id: team_id(receipt)?,
            created_by: user_id(receipt)?,
            name: body.name,
        })
        .await?;
    Ok(purchase.into())
}

/// Body of a power change.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PowerBody {
    /// Requested power state.
    pub on: bool,
}

/// Turn a computer on or off. A computer that is off keeps its disk.
#[utoipa::path(
    post,
    path = "/team/computers/{computer_id}/power",
    operation_id = "set_team_computer_power",
    params(("computer_id" = Uuid, Path)),
    request_body = PowerBody,
    responses((status = 200, body = ComputerStatus)),
)]
#[tracing::instrument(skip_all, fields(computer_id = %computer_id), err)]
pub async fn power<
    Repo: ComputerRepo,
    Plan: PaidPlan,
    Time: Clock,
    EntityAccess: EntityAccessService,
    Auth: MacroAuthorizationService,
    Attachment: FleetAttachmentSource,
>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, EntityAccess, Auth>,
    State(state): State<ComputerRouterState<Repo, Plan, Time, EntityAccess, Auth, Attachment>>,
    Path(computer_id): Path<ComputerId>,
    Json(body): Json<PowerBody>,
) -> Result<Json<ComputerStatus>, ComputersHttpError> {
    let team_id = team_id(&access.entity_access_receipt)?;
    Ok(Json(
        state
            .service
            .set_power(team_id, computer_id, body.on)
            .await?,
    ))
}

/// Retry a failed computer on the same computer row.
#[utoipa::path(
    post,
    path = "/team/computers/{computer_id}/retry",
    operation_id = "retry_team_computer",
    params(("computer_id" = Uuid, Path)),
    responses(
        (status = 200, body = ComputerStatus),
        (status = 404, body = ErrorResponse),
        (status = 409, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, fields(computer_id = %computer_id), err)]
pub async fn retry<
    Repo: ComputerRepo,
    Plan: PaidPlan,
    Time: Clock,
    EntityAccess: EntityAccessService,
    Auth: MacroAuthorizationService,
    Attachment: FleetAttachmentSource,
>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, EntityAccess, Auth>,
    State(state): State<ComputerRouterState<Repo, Plan, Time, EntityAccess, Auth, Attachment>>,
    Path(computer_id): Path<ComputerId>,
) -> Result<Json<ComputerStatus>, ComputersHttpError> {
    let team_id = team_id(&access.entity_access_receipt)?;
    Ok(Json(state.service.retry(team_id, computer_id).await?))
}

/// Mark the guided setup after buying the computer finished. Idempotent;
/// allowed to the team's owner and admins, like Claude sign-in.
#[utoipa::path(
    post,
    path = "/team/computers/{computer_id}/setup-complete",
    operation_id = "complete_team_computer_setup",
    params(("computer_id" = Uuid, Path)),
    responses(
        (status = 200, body = ComputerStatus),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, fields(computer_id = %computer_id), err)]
pub async fn complete_setup<
    Repo: ComputerRepo,
    Plan: PaidPlan,
    Time: Clock,
    EntityAccess: EntityAccessService,
    Auth: MacroAuthorizationService,
    Attachment: FleetAttachmentSource,
>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, EntityAccess, Auth>,
    State(state): State<ComputerRouterState<Repo, Plan, Time, EntityAccess, Auth, Attachment>>,
    Path(computer_id): Path<ComputerId>,
) -> Result<Json<ComputerStatus>, ComputersHttpError> {
    let team_id = team_id(&access.entity_access_receipt)?;
    Ok(Json(
        state.service.complete_setup(team_id, computer_id).await?,
    ))
}

/// Body of a release.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseBody {
    /// The computer's name, typed to confirm.
    pub confirm_name: String,
}

/// Destroy the computer and its disks now.
#[utoipa::path(
    post,
    path = "/team/computers/{computer_id}/release",
    operation_id = "release_team_computer",
    params(("computer_id" = Uuid, Path)),
    request_body = ReleaseBody,
    responses(
        (status = 200, body = ComputerStatus),
        (status = 400, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, fields(computer_id = %computer_id), err)]
pub async fn release<
    Repo: ComputerRepo,
    Plan: PaidPlan,
    Time: Clock,
    EntityAccess: EntityAccessService,
    Auth: MacroAuthorizationService,
    Attachment: FleetAttachmentSource,
>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, EntityAccess, Auth>,
    _holder: NotAccountManagerExtractor<Auth>,
    State(state): State<ComputerRouterState<Repo, Plan, Time, EntityAccess, Auth, Attachment>>,
    Path(computer_id): Path<ComputerId>,
    Json(body): Json<ReleaseBody>,
) -> Result<Json<ComputerStatus>, ComputersHttpError> {
    let team_id = team_id(&access.entity_access_receipt)?;
    Ok(Json(
        state
            .service
            .release_now(team_id, computer_id, &body.confirm_name)
            .await?,
    ))
}

/// An HTTP view of [`ComputerError`].
#[derive(Debug)]
pub struct ComputersHttpError(ComputerError);

impl From<ComputerError> for ComputersHttpError {
    fn from(error: ComputerError) -> Self {
        Self(error)
    }
}

impl std::fmt::Display for ComputersHttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl IntoResponse for ComputersHttpError {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            ComputerError::FleetUnavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            ComputerError::RolloutDisabled => StatusCode::FORBIDDEN,
            ComputerError::NotFound => StatusCode::NOT_FOUND,
            ComputerError::SoldOut
            | ComputerError::NotPurchased
            | ComputerError::PurchaseKeyConflict
            | ComputerError::NeedsAttention
            | ComputerError::Rejected(_) => StatusCode::CONFLICT,
            ComputerError::BadRequest(_)
            | ComputerError::ConfirmationMismatch
            | ComputerError::InvalidName(_) => StatusCode::BAD_REQUEST,
            ComputerError::PaidPlan(PaidPlanError::NoSubscription) => {
                StatusCode::UNPROCESSABLE_ENTITY
            }
            ComputerError::PaidPlan(PaidPlanError::TeamOnTrial) => StatusCode::FORBIDDEN,
            ComputerError::PaidPlan(PaidPlanError::Provider(_)) => StatusCode::BAD_GATEWAY,
            ComputerError::Internal(report) => {
                tracing::error!(error = ?report, "computer request failed");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        let message = match &self.0 {
            ComputerError::Internal(_) => "internal error".to_owned(),
            other => other.to_string(),
        };
        let code = match &self.0 {
            ComputerError::PaidPlan(PaidPlanError::TeamOnTrial) => {
                Some(PurchaseRefusalCode::TeamOnTrial)
            }
            ComputerError::SoldOut => Some(PurchaseRefusalCode::NoRoom),
            _ => None,
        };
        (
            status,
            Json(ComputersErrorBody {
                message: message.into(),
                code,
            }),
        )
            .into_response()
    }
}

/// [`ErrorResponse`] plus a stable code for errors the web app shows its
/// own way rather than as a message.
#[derive(serde::Serialize)]
struct ComputersErrorBody {
    message: std::borrow::Cow<'static, str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<PurchaseRefusalCode>,
}

#[cfg(test)]
mod test;
