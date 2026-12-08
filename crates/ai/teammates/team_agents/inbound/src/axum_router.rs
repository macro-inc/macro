//! HTTP routes for agent teammates, nested at `/team_agents` in the auth
//! service, and the internal enrollment route the computer operator calls.

#[cfg(test)]
mod test;

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post},
};
use hosted_runtimes_core::agent::AgentEnrollment;
use hosted_runtimes_core::models::PurchaseRefusalCode;
use macro_authorization_inbound::USER_API_KEY_HEADER;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use model_error_response::ErrorResponse;
use serde::Deserialize;
use uuid::Uuid;
use {
    entity_access_core::models::AdminTeamRole, entity_access_core::models::MemberTeamRole,
    entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::MacroUserTeamExtractorV2,
};
use {
    hosted_runtimes_core::agent::AgentEnrollmentError,
    hosted_runtimes_core::enrollment::EnrollmentGeneration,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::AccountHolderOrInternal,
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
};

use team_agents_core::browser_network::BrowserCountry;
use team_agents_core::models::{
    AgentApiKey, ComputerId, CreateTeamAgent, TeamAgent, TeamAgentError, TeamAgents,
    UpdateTeamAgent,
};
use team_agents_core::ports::TeamAgentService;
use team_agents_core::voice::AgentVoice;

/// Router state.
pub struct TeamAgentsRouterState<S, Eas, Auth> {
    /// The team agent service.
    pub service: Arc<S>,
    /// The entity access service, for team role checks.
    pub entity_access_service: Arc<Eas>,
    /// State for request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<S, Eas, Auth> Clone for TeamAgentsRouterState<S, Eas, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            entity_access_service: self.entity_access_service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<S, Eas, Auth> FromRef<TeamAgentsRouterState<S, Eas, Auth>> for Arc<Eas> {
    fn from_ref(state: &TeamAgentsRouterState<S, Eas, Auth>) -> Self {
        state.entity_access_service.clone()
    }
}

impl<S, Eas, Auth> FromRef<TeamAgentsRouterState<S, Eas, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &TeamAgentsRouterState<S, Eas, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// A [`TeamAgentError`] as the HTTP response the router sends for it.
#[derive(Debug)]
pub struct TeamAgentApiError(pub TeamAgentError);

impl std::fmt::Display for TeamAgentApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl From<TeamAgentError> for TeamAgentApiError {
    fn from(error: TeamAgentError) -> Self {
        Self(error)
    }
}

impl IntoResponse for TeamAgentApiError {
    fn into_response(self) -> Response {
        let Self(team_error) = self;
        let status = match &team_error {
            TeamAgentError::InvalidName
            | TeamAgentError::InvalidProfile
            | TeamAgentError::InvalidAvatar
            | TeamAgentError::InvalidPurchaseKey
            | TeamAgentError::InvalidAgentId
            | TeamAgentError::InvalidCursor
            | TeamAgentError::NothingToChange
            | TeamAgentError::PortraitWithoutPicture => StatusCode::BAD_REQUEST,
            TeamAgentError::UnknownVoice
            | TeamAgentError::InvalidMonth
            | TeamAgentError::InvalidMailPage => StatusCode::BAD_REQUEST,
            TeamAgentError::NotFound
            | TeamAgentError::NoVoice
            | TeamAgentError::MessageNotFound => StatusCode::NOT_FOUND,
            TeamAgentError::NotEnabled | TeamAgentError::Forbidden(_) => StatusCode::FORBIDDEN,
            TeamAgentError::ComputerUnavailable(_)
            | TeamAgentError::NoRoom
            | TeamAgentError::PurchaseConfirming
            | TeamAgentError::ComputerBusy
            | TeamAgentError::InviteInProgress
            | TeamAgentError::ImportContended => StatusCode::CONFLICT,
            TeamAgentError::RepoUnavailable(_)
            | TeamAgentError::VoiceUnavailable(_)
            | TeamAgentError::MailUnavailable(_) => StatusCode::BAD_GATEWAY,
            TeamAgentError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let message = match &team_error {
            TeamAgentError::Internal(error) => {
                tracing::error!(error = ?error, "agent teammate request failed");
                "internal error".to_owned()
            }
            TeamAgentError::RepoUnavailable(error) => {
                tracing::error!(error = ?error, "the workspace repository service failed");
                team_error.to_string()
            }
            TeamAgentError::VoiceUnavailable(error) => {
                tracing::error!(error = ?error, "a voice request failed");
                team_error.to_string()
            }
            TeamAgentError::MailUnavailable(error) => {
                tracing::error!(error = ?error, "an agent mailbox read failed");
                team_error.to_string()
            }
            other => other.to_string(),
        };
        let code = match &team_error {
            TeamAgentError::NoRoom => Some(PurchaseRefusalCode::NoRoom),
            TeamAgentError::InviteInProgress => Some(PurchaseRefusalCode::InviteInProgress),
            TeamAgentError::ComputerBusy => Some(PurchaseRefusalCode::ComputerBusy),
            _ => None,
        };
        (status, Json(TeamAgentErrorBody { message, code })).into_response()
    }
}

/// [`ErrorResponse`] plus a stable code for refusals the invite dialog shows
/// its own way rather than as a message.
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct TeamAgentErrorBody {
    /// Human-readable message.
    message: String,
    /// Set for refusals the client handles by kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<PurchaseRefusalCode>,
}

/// The team agents router:
///
/// - `POST /` — a team admin invites an agent teammate and buys its computer.
/// - `GET /` — a team member lists the team's agents.
/// - `PATCH /me` — an agent changes its own name, picture or job
///   description.
/// - `POST /me/online` — an agent reports that it is online.
/// - `PATCH /{agent_user_id}` — a team admin changes the agent's name,
///   picture or job description.
/// - `DELETE /{agent_user_id}` — a team admin removes an agent.
/// - `GET`/`PUT /{agent_user_id}/voice` — a team admin reads or changes the
///   agent's call voice.
/// - `GET`/`PUT /{agent_user_id}/browser_country` — a team admin reads or
///   changes the country the agent's browser exits in.
pub fn team_agents_router<S, Eas, Auth, T>(state: TeamAgentsRouterState<S, Eas, Auth>) -> Router<T>
where
    S: TeamAgentService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
    T: Send + Sync + 'static,
{
    Router::new()
        .route(
            "/",
            post(create_team_agent_handler::<S, Eas, Auth>)
                .get(list_team_agents_handler::<S, Eas, Auth>),
        )
        .route("/me", patch(update_own_team_agent_handler::<S, Eas, Auth>))
        .route("/me/online", post(agent_online_handler::<S, Eas, Auth>))
        .route(
            "/{agent_user_id}",
            delete(delete_team_agent_handler::<S, Eas, Auth>)
                .patch(update_team_agent_handler::<S, Eas, Auth>),
        )
        .route(
            "/{agent_user_id}/voice",
            get(get_team_agent_voice_handler::<S, Eas, Auth>)
                .put(set_team_agent_voice_handler::<S, Eas, Auth>),
        )
        .route(
            "/{agent_user_id}/browser_country",
            get(get_team_agent_browser_country_handler::<S, Eas, Auth>)
                .put(set_team_agent_browser_country_handler::<S, Eas, Auth>),
        )
        .with_state(state)
}

/// Invite an agent teammate and buy its computer. Requires a team admin or
/// owner using their own credential. The agent comes back `provisioning`.
#[utoipa::path(
    post,
    tag = "team-agents",
    operation_id = "create_team_agent",
    path = "/team_agents",
    request_body = CreateTeamAgent,
    responses(
        (status = 201, body = TeamAgent),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 409, body = TeamAgentErrorBody, description = "No room for a computer (`no_room`), or the invite is in flight (`invite_in_progress`); nothing was created"),
        (status = 500, body = ErrorResponse),
        (status = 502, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn create_team_agent_handler<S, Eas, Auth>(
    authorization: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: axum::http::HeaderMap,
    access: MacroUserTeamExtractorV2<AdminTeamRole, Eas, Auth>,
    State(state): State<TeamAgentsRouterState<S, Eas, Auth>>,
    Json(body): Json<CreateTeamAgent>,
) -> Result<(StatusCode, Json<TeamAgent>), TeamAgentApiError>
where
    S: TeamAgentService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    // Creating one adds a member to the team, mints its key and buys a
    // computer: a person does that, never an agent's program (a credential
    // signed for an agent or a routine run, or the code-mode header).
    let attribution = authorization.authorization.user.attribution();
    if macro_authorization_inbound::is_program_run(attribution, &headers) {
        tracing::warn!(?attribution, "refused creating a team agent to a program");
        return Err(TeamAgentApiError(TeamAgentError::Forbidden(
            "An agent's program cannot add an agent teammate: it adds a team member and buys a computer. Tell the user to add one in Macro, under Settings, Agents.",
        )));
    }
    let agent = state
        .service
        .create(access.entity_access_receipt, body)
        .await?;
    Ok((StatusCode::CREATED, Json(agent)))
}

/// The caller's team's agents, with their computers' status.
#[utoipa::path(
    get,
    tag = "team-agents",
    operation_id = "list_team_agents",
    path = "/team_agents",
    responses(
        (status = 200, body = TeamAgents),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn list_team_agents_handler<S, Eas, Auth>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<TeamAgentsRouterState<S, Eas, Auth>>,
) -> Result<Json<TeamAgents>, TeamAgentApiError>
where
    S: TeamAgentService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    Ok(Json(
        state.service.list(access.entity_access_receipt).await?,
    ))
}

/// The calling agent reports that it is online, with its own credential.
/// The first report makes it `running` and tells its inviter it is ready;
/// later ones change nothing. 404 for an account that isn't an agent of its
/// team.
#[utoipa::path(
    post,
    tag = "team-agents",
    operation_id = "report_team_agent_online",
    path = "/team_agents/me/online",
    responses(
        (status = 204),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn agent_online_handler<S, Eas, Auth>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<TeamAgentsRouterState<S, Eas, Auth>>,
    headers: HeaderMap,
) -> Result<StatusCode, TeamAgentApiError>
where
    S: TeamAgentService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    // The API key the report authenticated with, which the extractor has
    // already verified is this agent's; another credential carries none.
    let presented_key = headers
        .get(USER_API_KEY_HEADER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| AgentApiKey::parse(value.to_owned()).ok());
    state
        .service
        .agent_online(access.entity_access_receipt, presented_key)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The calling agent changes its own name, picture (a drawn portrait's look
/// or an uploaded image) or job description, with its own credential; each
/// is checked as at invite, and the change shows wherever Macro shows the
/// agent, as an admin's edit does. Only its own record: 404 for an account
/// that isn't an agent of its team. Answers with the agent as the list shows
/// it.
#[utoipa::path(
    patch,
    tag = "team-agents",
    operation_id = "update_own_team_agent",
    path = "/team_agents/me",
    request_body = UpdateTeamAgent,
    responses(
        (status = 200, body = TeamAgent),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 502, body = ErrorResponse, description = "Saved for Macro, but the agent's repository did not take it; saving again finishes"),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn update_own_team_agent_handler<S, Eas, Auth>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<TeamAgentsRouterState<S, Eas, Auth>>,
    Json(body): Json<UpdateTeamAgent>,
) -> Result<Json<TeamAgent>, TeamAgentApiError>
where
    S: TeamAgentService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    Ok(Json(
        state
            .service
            .update_own(access.entity_access_receipt, body)
            .await?,
    ))
}

/// Path for one agent.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Path)]
pub struct AgentPath {
    /// The agent's Macro user id.
    pub agent_user_id: String,
}

/// Change an agent teammate's name, picture or job description, at least
/// one; each is checked as at invite. The name and picture show wherever
/// Macro shows the agent; the name and job description are also committed to
/// its workspace repository, where the agent reads them. Requires a team
/// admin or owner. Answers with the agent as the list shows it.
#[utoipa::path(
    patch,
    tag = "team-agents",
    operation_id = "update_team_agent",
    path = "/team_agents/{agent_user_id}",
    params(AgentPath),
    request_body = UpdateTeamAgent,
    responses(
        (status = 200, body = TeamAgent),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 502, body = ErrorResponse, description = "Saved for Macro, but the agent's repository did not take it; saving again finishes"),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn update_team_agent_handler<S, Eas, Auth>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, Eas, Auth>,
    State(state): State<TeamAgentsRouterState<S, Eas, Auth>>,
    Path(path): Path<AgentPath>,
    Json(body): Json<UpdateTeamAgent>,
) -> Result<Json<TeamAgent>, TeamAgentApiError>
where
    S: TeamAgentService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let agent = MacroUserIdStr::parse_from_str(&path.agent_user_id)
        .map(MacroUserIdStr::into_owned)
        .map_err(|_| TeamAgentError::InvalidAgentId)?;
    Ok(Json(
        state
            .service
            .update(access.entity_access_receipt, &agent, body)
            .await?,
    ))
}

/// Remove an agent teammate: release its computer, revoke its connections,
/// delete its mailbox and repository, take it off the team and deactivate its
/// account, so what it shared stays. Requires a team admin or owner.
#[utoipa::path(
    delete,
    tag = "team-agents",
    operation_id = "delete_team_agent",
    path = "/team_agents/{agent_user_id}",
    params(AgentPath),
    responses(
        (status = 204),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 502, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn delete_team_agent_handler<S, Eas, Auth>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, Eas, Auth>,
    State(state): State<TeamAgentsRouterState<S, Eas, Auth>>,
    Path(path): Path<AgentPath>,
) -> Result<StatusCode, TeamAgentApiError>
where
    S: TeamAgentService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let agent = MacroUserIdStr::parse_from_str(&path.agent_user_id)
        .map(MacroUserIdStr::into_owned)
        .map_err(|_| TeamAgentError::InvalidAgentId)?;
    state
        .service
        .delete(access.entity_access_receipt, &agent)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The agent's call voice, as committed in its workspace repository.
/// Requires a team admin or owner.
#[utoipa::path(
    get,
    tag = "team-agents",
    operation_id = "get_team_agent_voice",
    path = "/team_agents/{agent_user_id}/voice",
    params(AgentPath),
    responses(
        (status = 200, body = AgentVoice),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 502, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_team_agent_voice_handler<S, Eas, Auth>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, Eas, Auth>,
    State(state): State<TeamAgentsRouterState<S, Eas, Auth>>,
    Path(path): Path<AgentPath>,
) -> Result<Json<AgentVoice>, TeamAgentApiError>
where
    S: TeamAgentService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let agent = MacroUserIdStr::parse_from_str(&path.agent_user_id)
        .map(MacroUserIdStr::into_owned)
        .map_err(|_| TeamAgentError::InvalidAgentId)?;
    Ok(Json(
        state
            .service
            .voice(access.entity_access_receipt, &agent)
            .await?,
    ))
}

/// Change the agent's call voice: a commit to its workspace repository that
/// its next call picks up. Requires a team admin or owner.
#[utoipa::path(
    put,
    tag = "team-agents",
    operation_id = "set_team_agent_voice",
    path = "/team_agents/{agent_user_id}/voice",
    params(AgentPath),
    request_body = AgentVoice,
    responses(
        (status = 200, body = AgentVoice),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 502, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn set_team_agent_voice_handler<S, Eas, Auth>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, Eas, Auth>,
    State(state): State<TeamAgentsRouterState<S, Eas, Auth>>,
    Path(path): Path<AgentPath>,
    Json(voice): Json<AgentVoice>,
) -> Result<Json<AgentVoice>, TeamAgentApiError>
where
    S: TeamAgentService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let agent = MacroUserIdStr::parse_from_str(&path.agent_user_id)
        .map(MacroUserIdStr::into_owned)
        .map_err(|_| TeamAgentError::InvalidAgentId)?;
    Ok(Json(
        state
            .service
            .set_voice(access.entity_access_receipt, &agent, voice)
            .await?,
    ))
}

/// The country the agent's browser exits the residential pool in. Requires
/// a team admin or owner.
#[utoipa::path(
    get,
    tag = "team-agents",
    operation_id = "get_team_agent_browser_country",
    path = "/team_agents/{agent_user_id}/browser_country",
    params(AgentPath),
    responses(
        (status = 200, body = BrowserCountry),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_team_agent_browser_country_handler<S, Eas, Auth>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, Eas, Auth>,
    State(state): State<TeamAgentsRouterState<S, Eas, Auth>>,
    Path(path): Path<AgentPath>,
) -> Result<Json<BrowserCountry>, TeamAgentApiError>
where
    S: TeamAgentService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let agent = MacroUserIdStr::parse_from_str(&path.agent_user_id)
        .map(MacroUserIdStr::into_owned)
        .map_err(|_| TeamAgentError::InvalidAgentId)?;
    Ok(Json(
        state
            .service
            .browser_country(access.entity_access_receipt, &agent)
            .await?,
    ))
}

/// Change the country the agent's browser exits the residential pool in;
/// its computer reads it again when its agent environment changes, it boots,
/// or its browser is restarted on purpose. Requires a team admin or owner.
#[utoipa::path(
    put,
    tag = "team-agents",
    operation_id = "set_team_agent_browser_country",
    path = "/team_agents/{agent_user_id}/browser_country",
    params(AgentPath),
    request_body = BrowserCountry,
    responses(
        (status = 200, body = BrowserCountry),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn set_team_agent_browser_country_handler<S, Eas, Auth>(
    access: MacroUserTeamExtractorV2<AdminTeamRole, Eas, Auth>,
    State(state): State<TeamAgentsRouterState<S, Eas, Auth>>,
    Path(path): Path<AgentPath>,
    Json(country): Json<BrowserCountry>,
) -> Result<Json<BrowserCountry>, TeamAgentApiError>
where
    S: TeamAgentService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let agent = MacroUserIdStr::parse_from_str(&path.agent_user_id)
        .map(MacroUserIdStr::into_owned)
        .map_err(|_| TeamAgentError::InvalidAgentId)?;
    Ok(Json(
        state
            .service
            .set_browser_country(access.entity_access_receipt, &agent, country)
            .await?,
    ))
}

/// State for the internal enrollment route.
pub struct AgentEnrollmentRouterState<S, Auth> {
    /// The team agent service.
    pub service: Arc<S>,
    /// State for request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<S, Auth> Clone for AgentEnrollmentRouterState<S, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<S, Auth> FromRef<AgentEnrollmentRouterState<S, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &AgentEnrollmentRouterState<S, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// Internal-only: `POST /team_agent_enrollment/{computer_id}/{generation}`,
/// the agent part of a computer's enrollment, for the computer operator;
/// `POST /team_agent_enrollment/{computer_id}/{generation}/redeliver`, the
/// same for its running guest, keeping the agent's current API key until it
/// reports online with the new one; and
/// `DELETE /team_agent_removal/{team_id}/{agent_user_id}`, finishing an
/// agent's removal, for operators.
pub fn agent_enrollment_router<S, Auth, T>(state: AgentEnrollmentRouterState<S, Auth>) -> Router<T>
where
    S: TeamAgentService,
    Auth: MacroAuthorizationService,
    T: Send + Sync + 'static,
{
    Router::new()
        .route(
            "/team_agent_enrollment/{computer_id}/{generation}",
            post(issue_agent_enrollment_handler::<S, Auth>),
        )
        .route(
            "/team_agent_enrollment/{computer_id}/{generation}/redeliver",
            post(redeliver_agent_enrollment_handler::<S, Auth>),
        )
        .route(
            "/team_agent_removal/{team_id}/{agent_user_id}",
            delete(finish_team_agent_removal_handler::<S, Auth>),
        )
        .with_state(state)
}

/// Finish removing an agent from a team, seated or not: everything its
/// removal releases goes, and its account stays deactivated. 204 when done,
/// also when there was nothing left; 404 for an account that isn't an
/// agent's or is seated on another team. Safe to repeat.
#[tracing::instrument(skip_all, fields(%team_id), err)]
pub async fn finish_team_agent_removal_handler<S, Auth>(
    _authorization: MacroAuthorizationExtractor<Auth, InternalOnly>,
    State(state): State<AgentEnrollmentRouterState<S, Auth>>,
    Path((team_id, agent_user_id)): Path<(Uuid, String)>,
) -> Result<StatusCode, TeamAgentApiError>
where
    S: TeamAgentService,
    Auth: MacroAuthorizationService,
{
    let agent = MacroUserIdStr::parse_from_str(&agent_user_id)
        .map(MacroUserIdStr::into_owned)
        .map_err(|_| TeamAgentError::InvalidAgentId)?;
    state.service.finish_removal(team_id, &agent).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Fresh credentials and environment for the agent a computer runs: 200 with
/// the enrollment, 204 when the computer runs no agent. Never cached.
#[tracing::instrument(skip_all, fields(%computer_id, generation), err)]
pub async fn issue_agent_enrollment_handler<S, Auth>(
    _authorization: MacroAuthorizationExtractor<Auth, InternalOnly>,
    State(state): State<AgentEnrollmentRouterState<S, Auth>>,
    Path((computer_id, generation)): Path<(Uuid, u32)>,
) -> Result<Response, StatusCode>
where
    S: TeamAgentService,
    Auth: MacroAuthorizationService,
{
    let issued = state
        .service
        .issue_enrollment(
            ComputerId::new_from_uuid(computer_id),
            EnrollmentGeneration::new(generation),
        )
        .await;
    enrollment_response(issued)
}

/// [`issue_agent_enrollment_handler`] for the computer's running guest: the
/// agent's current API key keeps working until it reports online with the
/// one issued here.
#[tracing::instrument(skip_all, fields(%computer_id, generation), err)]
pub async fn redeliver_agent_enrollment_handler<S, Auth>(
    _authorization: MacroAuthorizationExtractor<Auth, InternalOnly>,
    State(state): State<AgentEnrollmentRouterState<S, Auth>>,
    Path((computer_id, generation)): Path<(Uuid, u32)>,
) -> Result<Response, StatusCode>
where
    S: TeamAgentService,
    Auth: MacroAuthorizationService,
{
    let issued = state
        .service
        .redeliver_enrollment(
            ComputerId::new_from_uuid(computer_id),
            EnrollmentGeneration::new(generation),
        )
        .await;
    enrollment_response(issued)
}

/// 200 with the enrollment, never cached; 204 when the computer runs no agent.
fn enrollment_response(
    issued: Result<Option<AgentEnrollment>, AgentEnrollmentError>,
) -> Result<Response, StatusCode> {
    let issued = issued.map_err(|error| match error {
        AgentEnrollmentError::NotFound => StatusCode::NOT_FOUND,
        AgentEnrollmentError::Unavailable | AgentEnrollmentError::IssuanceFailed => {
            StatusCode::SERVICE_UNAVAILABLE
        }
    })?;
    Ok(match issued {
        Some(enrollment) => {
            ([(header::CACHE_CONTROL, "no-store")], Json(enrollment)).into_response()
        }
        None => StatusCode::NO_CONTENT.into_response(),
    })
}
