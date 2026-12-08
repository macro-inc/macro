//! What team admins see of an agent beside its DM, nested at `/team_agents`
//! in the auth service next to [`super::axum_router::team_agents_router`]:
//! its email, read only, and its costs. Tested with the other routes in
//! `axum_router/test.rs`.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, Path, Query, State},
    routing::get,
};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use model_error_response::ErrorResponse;
use serde::Deserialize;
use {
    entity_access_core::models::AdminTeamRole, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::MacroUserTeamExtractorV2,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};

use super::axum_router::{AgentPath, TeamAgentApiError};
use team_agents_core::models::TeamAgentError;
use team_agents_core::oversight::{
    CostMonth, MailPageRequest, TeamAgentCosts, TeamAgentMail, TeamAgentMailPage, TeamAgentMailbox,
    TeamAgentOversight,
};

/// Router state.
pub struct TeamAgentOversightRouterState<Oversight, Eas, Auth> {
    /// The oversight reads.
    pub service: Arc<Oversight>,
    /// The entity access service, for team role checks.
    pub entity_access_service: Arc<Eas>,
    /// State for request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<Oversight, Eas, Auth> Clone for TeamAgentOversightRouterState<Oversight, Eas, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            entity_access_service: self.entity_access_service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Oversight, Eas, Auth> FromRef<TeamAgentOversightRouterState<Oversight, Eas, Auth>>
    for Arc<Eas>
{
    fn from_ref(state: &TeamAgentOversightRouterState<Oversight, Eas, Auth>) -> Self {
        state.entity_access_service.clone()
    }
}

impl<Oversight, Eas, Auth> FromRef<TeamAgentOversightRouterState<Oversight, Eas, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &TeamAgentOversightRouterState<Oversight, Eas, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// The oversight router, all for a team admin or owner of the agent's team:
///
/// - `GET /{agent_user_id}/mailbox` — the agent's address, if it has one.
/// - `GET /{agent_user_id}/mailbox/messages` — a page of its mail.
/// - `GET /{agent_user_id}/mailbox/messages/{message_id}` — one message.
/// - `GET /{agent_user_id}/costs` — what it cost in a month.
pub fn team_agent_oversight_router<Oversight, Eas, Auth, T>(
    state: TeamAgentOversightRouterState<Oversight, Eas, Auth>,
) -> Router<T>
where
    Oversight: TeamAgentOversight,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
    T: Send + Sync + 'static,
{
    Router::new()
        .route(
            "/{agent_user_id}/mailbox",
            get(get_team_agent_mailbox_handler::<Oversight, Eas, Auth>),
        )
        .route(
            "/{agent_user_id}/mailbox/messages",
            get(list_team_agent_mail_handler::<Oversight, Eas, Auth>),
        )
        .route(
            "/{agent_user_id}/mailbox/messages/{message_id}",
            get(get_team_agent_mail_message_handler::<Oversight, Eas, Auth>),
        )
        .route(
            "/{agent_user_id}/costs",
            get(get_team_agent_costs_handler::<Oversight, Eas, Auth>),
        )
        .with_state(state)
}

fn agent(path: &str) -> Result<MacroUserIdStr<'static>, TeamAgentError> {
    MacroUserIdStr::parse_from_str(path)
        .map(MacroUserIdStr::into_owned)
        .map_err(|_| TeamAgentError::InvalidAgentId)
}

/// The agent's email address, read only; `address` is `null` until the
/// agent first uses email. Requires a team admin or owner.
#[utoipa::path(
    get,
    tag = "team-agents",
    operation_id = "get_team_agent_mailbox",
    path = "/team_agents/{agent_user_id}/mailbox",
    params(AgentPath),
    responses(
        (status = 200, body = TeamAgentMailbox),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 502, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_team_agent_mailbox_handler<Oversight, Eas, Auth>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, Eas, Auth>,
    State(state): State<TeamAgentOversightRouterState<Oversight, Eas, Auth>>,
    Path(path): Path<AgentPath>,
) -> Result<Json<TeamAgentMailbox>, TeamAgentApiError>
where
    Oversight: TeamAgentOversight,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let agent = agent(&path.agent_user_id)?;
    Ok(Json(
        state
            .service
            .mailbox(access.entity_access_receipt, &agent)
            .await?,
    ))
}

/// Which page of the agent's mail to read.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MailPageQuery {
    /// The previous page's `nextCursor`.
    pub cursor: Option<String>,
    /// 1 to 50; 20 when absent.
    pub limit: Option<u8>,
}

/// A page of the agent's mail, newest first, with one-line previews; empty
/// until the agent first uses email. Requires a team admin or owner.
#[utoipa::path(
    get,
    tag = "team-agents",
    operation_id = "list_team_agent_mail",
    path = "/team_agents/{agent_user_id}/mailbox/messages",
    params(AgentPath, MailPageQuery),
    responses(
        (status = 200, body = TeamAgentMailPage),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 502, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn list_team_agent_mail_handler<Oversight, Eas, Auth>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, Eas, Auth>,
    State(state): State<TeamAgentOversightRouterState<Oversight, Eas, Auth>>,
    Path(path): Path<AgentPath>,
    Query(query): Query<MailPageQuery>,
) -> Result<Json<TeamAgentMailPage>, TeamAgentApiError>
where
    Oversight: TeamAgentOversight,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let agent = agent(&path.agent_user_id)?;
    let page = MailPageRequest {
        cursor: query.cursor,
        limit: query.limit,
    };
    Ok(Json(
        state
            .service
            .mail(access.entity_access_receipt, &agent, page)
            .await?,
    ))
}

/// Path for one message of an agent's mailbox.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Path)]
pub struct AgentMailPath {
    /// The agent's Macro user id.
    pub agent_user_id: String,
    /// The message's id, from the list.
    pub message_id: String,
}

/// One message of the agent's mailbox, read only. Requires a team admin or
/// owner.
#[utoipa::path(
    get,
    tag = "team-agents",
    operation_id = "get_team_agent_mail_message",
    path = "/team_agents/{agent_user_id}/mailbox/messages/{message_id}",
    params(AgentMailPath),
    responses(
        (status = 200, body = TeamAgentMail),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 502, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_team_agent_mail_message_handler<Oversight, Eas, Auth>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, Eas, Auth>,
    State(state): State<TeamAgentOversightRouterState<Oversight, Eas, Auth>>,
    Path(path): Path<AgentMailPath>,
) -> Result<Json<TeamAgentMail>, TeamAgentApiError>
where
    Oversight: TeamAgentOversight,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let agent = agent(&path.agent_user_id)?;
    Ok(Json(
        state
            .service
            .mail_message(access.entity_access_receipt, &agent, &path.message_id)
            .await?,
    ))
}

/// Which month's costs to read.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CostsQuery {
    /// `YYYY-MM`, UTC; the current month when absent.
    pub month: Option<String>,
}

/// What the agent cost in a UTC month, per day: all its model usage at
/// provider cost, in cents, and the part counted against the AI allowance.
/// Requires a team admin or owner.
#[utoipa::path(
    get,
    tag = "team-agents",
    operation_id = "get_team_agent_costs",
    path = "/team_agents/{agent_user_id}/costs",
    params(AgentPath, CostsQuery),
    responses(
        (status = 200, body = TeamAgentCosts),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_team_agent_costs_handler<Oversight, Eas, Auth>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, Eas, Auth>,
    State(state): State<TeamAgentOversightRouterState<Oversight, Eas, Auth>>,
    Path(path): Path<AgentPath>,
    Query(query): Query<CostsQuery>,
) -> Result<Json<TeamAgentCosts>, TeamAgentApiError>
where
    Oversight: TeamAgentOversight,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let agent = agent(&path.agent_user_id)?;
    let month = query.month.as_deref().map(CostMonth::parse).transpose()?;
    Ok(Json(
        state
            .service
            .costs(access.entity_access_receipt, &agent, month)
            .await?,
    ))
}
