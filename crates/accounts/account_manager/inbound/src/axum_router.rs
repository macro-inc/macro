//! Axum router for account manager endpoints.

use std::sync::Arc;

#[cfg(test)]
mod test;

use axum::{
    Json, Router,
    extract::{FromRef, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, patch, post},
};
use macro_user_id::user_id::MacroUserIdStr;
use model_error_response::ErrorResponse;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use {
    macro_authorization_core::models::{
        CredentialAttribution, CredentialOrigin, MacroUserAuthentication,
    },
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::AccountHolderOrInternal,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::is_program_run,
};

use {
    entity_access_core::models::AdminTeamRole, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::MacroUserTeamExtractorV2,
};

use account_manager_core::{
    models::{
        AccountManagerDecision, AccountManagerError, AccountManagerGrant, AccountManagerGrantEvent,
        AccountManagerRequestRecord, AccountManagerRole, AccountManagerScope, ActorCredential,
        AgentAccountManagement, CallerSignIn, HistoryCursor, HistoryPage, ScopeSet,
        TeamAccountManagers, TeamAdmin,
    },
    ports::AccountManagerService,
};

/// Router state for account manager endpoints. `E` resolves the caller's
/// team role for the team admin routes.
pub struct AccountManagerRouterState<S, Auth, E> {
    service: Arc<S>,
    authorization_state: MacroAuthorizationState<Auth>,
    entity_access: Arc<E>,
}

impl<S, Auth, E> Clone for AccountManagerRouterState<S, Auth, E> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            authorization_state: self.authorization_state.clone(),
            entity_access: self.entity_access.clone(),
        }
    }
}

impl<S, Auth, E> AccountManagerRouterState<S, Auth, E> {
    /// Create router state from a shared service, authorization state and
    /// the entity access service that resolves team roles.
    pub fn new(
        service: Arc<S>,
        authorization_state: MacroAuthorizationState<Auth>,
        entity_access: Arc<E>,
    ) -> Self {
        Self {
            service,
            authorization_state,
            entity_access,
        }
    }
}

impl<S, Auth, E> FromRef<AccountManagerRouterState<S, Auth, E>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &AccountManagerRouterState<S, Auth, E>) -> Self {
        state.authorization_state.clone()
    }
}

impl<S, Auth, E> FromRef<AccountManagerRouterState<S, Auth, E>> for Arc<E> {
    fn from_ref(state: &AccountManagerRouterState<S, Auth, E>) -> Self {
        state.entity_access.clone()
    }
}

/// Build the account manager router. Every route refuses a manager credential,
/// so a manager can't change who manages the account it acts as.
pub fn account_manager_router<S, Auth, E, T>(
    state: AccountManagerRouterState<S, Auth, E>,
) -> Router<T>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
    E: EntityAccessService,
    T: Send + Sync + 'static,
{
    Router::new()
        .route(
            "/team",
            get(get_team_account_managers_handler::<S, Auth, E>)
                .put(set_team_account_managers_handler::<S, Auth, E>),
        )
        .route(
            "/",
            get(list_account_managers_handler::<S, Auth, E>)
                .post(request_account_manager_handler::<S, Auth, E>),
        )
        .route(
            "/history",
            get(list_account_manager_history_handler::<S, Auth, E>),
        )
        .route(
            "/{id}/activity",
            get(list_account_manager_activity_handler::<S, Auth, E>),
        )
        .route(
            "/with/{counterparty_id}",
            get(get_account_manager_pair_handler::<S, Auth, E>),
        )
        .route(
            "/{id}",
            get(get_account_manager_grant_handler::<S, Auth, E>)
                .delete(revoke_account_manager_grant_handler::<S, Auth, E>),
        )
        .route(
            "/{id}/response",
            post(respond_to_account_manager_request_handler::<S, Auth, E>),
        )
        .route(
            "/{id}/accept",
            post(accept_account_manager_grant_handler::<S, Auth, E>),
        )
        .route(
            "/{id}/token",
            post(claim_account_manager_token_handler::<S, Auth>),
        )
        .route(
            "/{id}/scopes",
            patch(set_account_manager_scopes_handler::<S, Auth, E>),
        )
        .route(
            "/{id}/renewal",
            post(renew_account_manager_grant_handler::<S, Auth, E>),
        )
        .route(
            "/agents/{agent_id}",
            get(get_agent_account_management_handler::<S, Auth, E>)
                .put(set_agent_account_management_handler::<S, Auth, E>),
        )
        .with_state(state)
}

/// Who manages an account is a person's decision, and an active grant lets
/// another account act in this one, so an agent's program ([`is_program_run`]:
/// a credential signed for an agent or a routine run, or the code-mode header)
/// can't ask, approve or accept. An agent account asks and accepts with its
/// own key, which signs no agent.
fn refuse_program(
    user: &MacroUserAuthentication,
    headers: &HeaderMap,
    grant: Option<Uuid>,
) -> Result<(), AccountManagerError> {
    let attribution = user.attribution();
    if is_program_run(attribution, headers) {
        tracing::warn!(
            ?attribution,
            ?grant,
            "refused an account manager change to a program"
        );
        return Err(AccountManagerError::Forbidden(
            "An agent's program cannot ask for, approve or accept an account manager. A person approves from the card in their DM or in Settings, Account Managers; an agent account asks and accepts with its own API key.",
        ));
    }
    Ok(())
}

/// The kind of credential a grant change was made with, for its history.
fn actor_credential(user: &MacroUserAuthentication) -> ActorCredential {
    match user.origin {
        CredentialOrigin::Session => ActorCredential::Session,
        CredentialOrigin::MacroApiJwt => ActorCredential::MacroApiJwt,
        CredentialOrigin::ScopedMacroApiJwt => ActorCredential::ScopedMacroApiJwt,
        CredentialOrigin::UserApiKey => ActorCredential::UserApiKey,
        CredentialOrigin::AccountManager(_) => ActorCredential::AccountManager,
        CredentialOrigin::Bot => ActorCredential::Bot,
        CredentialOrigin::Harness => ActorCredential::Harness,
        CredentialOrigin::Internal => ActorCredential::Internal,
    }
}

/// What managers did with an account is for the person to review, signed in
/// themselves: not an API key, an agent's program, or a service acting for
/// them.
fn require_session(user: &MacroUserAuthentication) -> Result<(), AccountManagerError> {
    if user.is_human_session() {
        return Ok(());
    }
    Err(AccountManagerError::Forbidden(
        "Account manager history is only readable from a signed-in session.",
    ))
}

/// Whether the caller is a person in their own signed-in session, the only
/// credential that may make a person's side of a grant (ask to be managed,
/// approve, renew or rescope a manager): not their API key, an API or scoped JWT, a manager's
/// credential or a program. The core decides which side needs it.
fn sign_in(user: &MacroUserAuthentication) -> CallerSignIn {
    if user.is_human_session() && user.attribution() == CredentialAttribution::Person {
        CallerSignIn::PersonalSession
    } else {
        CallerSignIn::Other
    }
}

/// Request body for asking for a grant.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RequestAccountManagerBody {
    /// The other account (`macro|...`).
    #[schema(value_type = String)]
    pub counterparty_id: MacroUserIdStr<'static>,
    /// The side the caller takes.
    pub caller_role: AccountManagerRole,
    /// What the grant would reach. Defaults to everything but `mail_send`.
    /// Asking again while your request is pending changes its scopes.
    #[serde(default)]
    #[schema(value_type = Option<Vec<AccountManagerScope>>)]
    pub scopes: Option<ScopeSet>,
}

/// Request body for responding to a request.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RespondToAccountManagerRequestBody {
    /// The response.
    pub decision: AccountManagerDecision,
    /// For an approval by the managed account: what the grant reaches, which
    /// may differ from what was asked. Defaults to the requested scopes. The
    /// manager may only send the requested scopes.
    #[serde(default)]
    #[schema(value_type = Option<Vec<AccountManagerScope>>)]
    pub scopes: Option<ScopeSet>,
}

/// Request body for changing what a grant reaches.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetAccountManagerScopesBody {
    /// The scopes the grant reaches from now on. Not empty.
    #[schema(value_type = Vec<AccountManagerScope>)]
    pub scopes: ScopeSet,
}

/// The managers of the caller's account.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountManagersList {
    /// Approved and active grants on the caller's account.
    pub grants: Vec<AccountManagerGrant>,
}

/// Where the caller and one other account stand.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountManagerPair {
    /// The newest grant between the two, in either direction and any status;
    /// `null` when they have never had one.
    pub grant: Option<AccountManagerGrant>,
}

/// What `POST /account-managers/{id}/token` answers now that managers act by
/// delegation.
pub const TOKEN_GONE: &str = "Account managers no longer get a token: an approved grant is active at once, and the manager acts for the account with its own API key and the grant id (the x-macro-account-manager-grant header, or asManaged() in the SDK). Update the agent or SDK.";

/// Path params addressing a grant.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Path)]
pub struct AccountManagerGrantParams {
    /// Grant id.
    pub id: Uuid,
}

/// Query params for a page of history or activity.
#[derive(Debug, Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AccountManagerHistoryQuery {
    /// `nextCursor` from the previous page; omit for the newest page.
    pub cursor: Option<String>,
    /// How many entries to return, at most 100. Defaults to 50.
    pub limit: Option<u32>,
}

impl AccountManagerHistoryQuery {
    const DEFAULT_LIMIT: u32 = 50;

    fn parts(&self) -> Result<(Option<HistoryCursor>, u32), AccountManagerError> {
        let cursor = self
            .cursor
            .as_deref()
            .map(|cursor| {
                HistoryCursor::decode(cursor)
                    .ok_or(AccountManagerError::BadRequest("invalid cursor"))
            })
            .transpose()?;
        Ok((cursor, self.limit.unwrap_or(Self::DEFAULT_LIMIT)))
    }
}

/// A page of the caller's grant history.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountManagerHistory {
    /// Events on every grant of the caller's account, newest first.
    pub events: Vec<AccountManagerGrantEvent>,
    /// Pass as `cursor` for the next page; `null` on the last.
    pub next_cursor: Option<String>,
}

/// A page of what one grant's credential did.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountManagerActivity {
    /// Requests the credential made, newest first.
    pub requests: Vec<AccountManagerRequestRecord>,
    /// Pass as `cursor` for the next page; `null` on the last.
    pub next_cursor: Option<String>,
}

fn next_cursor<T>(page: &HistoryPage<T>) -> Option<String> {
    page.next_cursor.map(|cursor| cursor.encode())
}

/// Read the history of every account manager grant on the caller's account,
/// ended ones included: who asked, approved, claimed and revoked, when, and
/// with which kind of credential. Signed-in sessions only.
#[utoipa::path(
    get,
    tag = "account-managers",
    operation_id = "list_account_manager_history",
    path = "/account-managers/history",
    params(AccountManagerHistoryQuery),
    responses(
        (status = 200, body = AccountManagerHistory),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn list_account_manager_history_handler<S, Auth, E>(
    State(state): State<AccountManagerRouterState<S, Auth, E>>,
    user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    Query(query): Query<AccountManagerHistoryQuery>,
) -> Result<Json<AccountManagerHistory>, AccountManagerApiError>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
    E: EntityAccessService,
{
    require_session(&user.authorization.user)?;
    let (cursor, limit) = query.parts()?;
    let page = state
        .service
        .history(&user.authorization.user.macro_user_id, cursor, limit)
        .await?;
    Ok(Json(AccountManagerHistory {
        next_cursor: next_cursor(&page),
        events: page.items,
    }))
}

/// Read the requests one grant on the caller's account made with its
/// credential: route template, method, status and time. Signed-in sessions
/// only.
#[utoipa::path(
    get,
    tag = "account-managers",
    operation_id = "list_account_manager_activity",
    path = "/account-managers/{id}/activity",
    params(AccountManagerGrantParams, AccountManagerHistoryQuery),
    responses(
        (status = 200, body = AccountManagerActivity),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn list_account_manager_activity_handler<S, Auth, E>(
    State(state): State<AccountManagerRouterState<S, Auth, E>>,
    user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    Path(params): Path<AccountManagerGrantParams>,
    Query(query): Query<AccountManagerHistoryQuery>,
) -> Result<Json<AccountManagerActivity>, AccountManagerApiError>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
    E: EntityAccessService,
{
    require_session(&user.authorization.user)?;
    let (cursor, limit) = query.parts()?;
    let page = state
        .service
        .grant_activity(
            &user.authorization.user.macro_user_id,
            params.id,
            cursor,
            limit,
        )
        .await?;
    Ok(Json(AccountManagerActivity {
        next_cursor: next_cursor(&page),
        requests: page.items,
    }))
}

/// Ask another account for manager access, in your DM with them.
#[utoipa::path(
    post,
    tag = "account-managers",
    operation_id = "request_account_manager",
    path = "/account-managers",
    request_body = RequestAccountManagerBody,
    responses(
        (status = 200, body = AccountManagerGrant),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 429, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn request_account_manager_handler<S, Auth, E>(
    State(state): State<AccountManagerRouterState<S, Auth, E>>,
    user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Json(body): Json<RequestAccountManagerBody>,
) -> Result<Json<AccountManagerGrant>, AccountManagerApiError>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
    E: EntityAccessService,
{
    refuse_program(&user.authorization.user, &headers, None)?;
    let grant = state
        .service
        .request(
            &user.authorization.user.macro_user_id,
            actor_credential(&user.authorization.user),
            &body.counterparty_id,
            body.caller_role,
            body.scopes,
            sign_in(&user.authorization.user),
        )
        .await?;
    Ok(Json(grant))
}

/// List the managers of the caller's account.
#[utoipa::path(
    get,
    tag = "account-managers",
    operation_id = "list_account_managers",
    path = "/account-managers",
    responses(
        (status = 200, body = AccountManagersList),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn list_account_managers_handler<S, Auth, E>(
    State(state): State<AccountManagerRouterState<S, Auth, E>>,
    user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
) -> Result<Json<AccountManagersList>, AccountManagerApiError>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
    E: EntityAccessService,
{
    let grants = state
        .service
        .list_managers(&user.authorization.user.macro_user_id)
        .await?;
    Ok(Json(AccountManagersList { grants }))
}

/// Read a grant the caller is part of.
#[utoipa::path(
    get,
    tag = "account-managers",
    operation_id = "get_account_manager_grant",
    path = "/account-managers/{id}",
    params(AccountManagerGrantParams),
    responses(
        (status = 200, body = AccountManagerGrant),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_account_manager_grant_handler<S, Auth, E>(
    State(state): State<AccountManagerRouterState<S, Auth, E>>,
    user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    Path(params): Path<AccountManagerGrantParams>,
) -> Result<Json<AccountManagerGrant>, AccountManagerApiError>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
    E: EntityAccessService,
{
    let grant = state
        .service
        .get(&user.authorization.user.macro_user_id, params.id)
        .await?;
    Ok(Json(grant))
}

/// Path params addressing the other account of a pair.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Path)]
pub struct AccountManagerPairParams {
    /// The other account (`macro|...`).
    #[param(value_type = String)]
    pub counterparty_id: MacroUserIdStr<'static>,
}

/// Read the newest grant between the caller and another account, whichever
/// side manages, in any status.
#[utoipa::path(
    get,
    tag = "account-managers",
    operation_id = "get_account_manager_pair",
    path = "/account-managers/with/{counterparty_id}",
    params(AccountManagerPairParams),
    responses(
        (status = 200, body = AccountManagerPair),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_account_manager_pair_handler<S, Auth, E>(
    State(state): State<AccountManagerRouterState<S, Auth, E>>,
    user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    Path(params): Path<AccountManagerPairParams>,
) -> Result<Json<AccountManagerPair>, AccountManagerApiError>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
    E: EntityAccessService,
{
    let grant = state
        .service
        .get_pair(
            &user.authorization.user.macro_user_id,
            &params.counterparty_id,
        )
        .await?;
    Ok(Json(AccountManagerPair { grant }))
}

/// Approve or decline a request the caller didn't make.
#[utoipa::path(
    post,
    tag = "account-managers",
    operation_id = "respond_to_account_manager_request",
    path = "/account-managers/{id}/response",
    params(AccountManagerGrantParams),
    request_body = RespondToAccountManagerRequestBody,
    responses(
        (status = 200, body = AccountManagerGrant),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn respond_to_account_manager_request_handler<S, Auth, E>(
    State(state): State<AccountManagerRouterState<S, Auth, E>>,
    user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Path(params): Path<AccountManagerGrantParams>,
    Json(body): Json<RespondToAccountManagerRequestBody>,
) -> Result<Json<AccountManagerGrant>, AccountManagerApiError>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
    E: EntityAccessService,
{
    // Declining only takes access away, so a program may still decline.
    if body.decision == AccountManagerDecision::Approve {
        refuse_program(&user.authorization.user, &headers, Some(params.id))?;
    }
    let grant = state
        .service
        .respond(
            &user.authorization.user.macro_user_id,
            actor_credential(&user.authorization.user),
            params.id,
            body.decision,
            body.scopes,
            sign_in(&user.authorization.user),
        )
        .await?;
    Ok(Json(grant))
}

/// Activate a grant approved before approval activated grants (a legacy
/// `approved` row), without issuing a key. Only the manager accepts, with its
/// own key.
#[utoipa::path(
    post,
    tag = "account-managers",
    operation_id = "accept_account_manager_grant",
    path = "/account-managers/{id}/accept",
    params(AccountManagerGrantParams),
    responses(
        (status = 200, body = AccountManagerGrant),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn accept_account_manager_grant_handler<S, Auth, E>(
    State(state): State<AccountManagerRouterState<S, Auth, E>>,
    user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Path(params): Path<AccountManagerGrantParams>,
) -> Result<Json<AccountManagerGrant>, AccountManagerApiError>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
    E: EntityAccessService,
{
    refuse_program(&user.authorization.user, &headers, Some(params.id))?;
    let grant = state
        .service
        .accept(
            &user.authorization.user.macro_user_id,
            actor_credential(&user.authorization.user),
            params.id,
        )
        .await?;
    Ok(Json(grant))
}

/// Gone: account managers act by delegation and no longer get a token. An
/// approved grant is active at once; a legacy approval is accepted with
/// `POST /account-managers/{id}/accept`. Left out of the OpenAPI document so
/// SDKs drop it; still routed so an old agent learns why.
#[tracing::instrument(err, skip_all)]
pub async fn claim_account_manager_token_handler<S, Auth>(
    _user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    Path(params): Path<AccountManagerGrantParams>,
) -> Result<Json<AccountManagerGrant>, AccountManagerApiError>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
{
    tracing::info!(grant_id = %params.id, "refused a token claim: managers act by delegation");
    Err(AccountManagerError::Gone(TOKEN_GONE).into())
}

/// Change what an approved or active grant reaches. Only the managed account,
/// from a signed-in session, may; an agent that needs more asks again.
#[utoipa::path(
    patch,
    tag = "account-managers",
    operation_id = "set_account_manager_scopes",
    path = "/account-managers/{id}/scopes",
    params(AccountManagerGrantParams),
    request_body = SetAccountManagerScopesBody,
    responses(
        (status = 200, body = AccountManagerGrant),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn set_account_manager_scopes_handler<S, Auth, E>(
    State(state): State<AccountManagerRouterState<S, Auth, E>>,
    user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Path(params): Path<AccountManagerGrantParams>,
    Json(body): Json<SetAccountManagerScopesBody>,
) -> Result<Json<AccountManagerGrant>, AccountManagerApiError>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
    E: EntityAccessService,
{
    refuse_program(&user.authorization.user, &headers, Some(params.id))?;
    let grant = state
        .service
        .set_scopes(
            &user.authorization.user.macro_user_id,
            params.id,
            body.scopes,
            sign_in(&user.authorization.user),
        )
        .await?;
    Ok(Json(grant))
}

/// Extend a manager's access to the caller's account for another 30 days,
/// restoring it if it expired or went idle. Only the managed account renews,
/// signed in with a personal session.
#[utoipa::path(
    post,
    tag = "account-managers",
    operation_id = "renew_account_manager_grant",
    path = "/account-managers/{id}/renewal",
    params(AccountManagerGrantParams),
    responses(
        (status = 200, body = AccountManagerGrant),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all, fields(grant_id = %params.id))]
pub async fn renew_account_manager_grant_handler<S, Auth, E>(
    State(state): State<AccountManagerRouterState<S, Auth, E>>,
    user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Path(params): Path<AccountManagerGrantParams>,
) -> Result<Json<AccountManagerGrant>, AccountManagerApiError>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
    E: EntityAccessService,
{
    refuse_program(&user.authorization.user, &headers, Some(params.id))?;
    let grant = state
        .service
        .renew(
            &user.authorization.user.macro_user_id,
            actor_credential(&user.authorization.user),
            params.id,
            sign_in(&user.authorization.user),
        )
        .await?;
    Ok(Json(grant))
}

/// End a grant. Either side may withdraw it.
#[utoipa::path(
    delete,
    tag = "account-managers",
    operation_id = "revoke_account_manager_grant",
    path = "/account-managers/{id}",
    params(AccountManagerGrantParams),
    responses(
        (status = 200, body = AccountManagerGrant),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn revoke_account_manager_grant_handler<S, Auth, E>(
    State(state): State<AccountManagerRouterState<S, Auth, E>>,
    user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    Path(params): Path<AccountManagerGrantParams>,
) -> Result<Json<AccountManagerGrant>, AccountManagerApiError>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
    E: EntityAccessService,
{
    let grant = state
        .service
        .revoke(
            &user.authorization.user.macro_user_id,
            actor_credential(&user.authorization.user),
            params.id,
        )
        .await?;
    Ok(Json(grant))
}

/// Request body for turning account managers on or off for the team.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetTeamAccountManagersBody {
    /// Whether the team's members may be managed.
    pub enabled: bool,
}

/// The admin's team, from the team-role check.
fn team_admin(
    team: &MacroUserTeamExtractorV2<AdminTeamRole, impl Sized, impl Sized>,
) -> Result<TeamAdmin, AccountManagerError> {
    let team_id = team
        .entity_access_receipt
        .entity()
        .entity_id
        .parse()
        .map_err(|_| AccountManagerError::NotFound)?;
    Ok(TeamAdmin { team_id })
}

/// Which accounts on the caller's team are managed, by which agent, and
/// whether the team allows account managers. Team admins and owners only.
#[utoipa::path(
    get,
    tag = "account-managers",
    operation_id = "get_team_account_managers",
    path = "/account-managers/team",
    responses(
        (status = 200, body = TeamAccountManagers),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_team_account_managers_handler<S, Auth, E>(
    State(state): State<AccountManagerRouterState<S, Auth, E>>,
    _user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    team: MacroUserTeamExtractorV2<AdminTeamRole, E, Auth>,
) -> Result<Json<TeamAccountManagers>, AccountManagerApiError>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
    E: EntityAccessService,
{
    let team = state
        .service
        .team_account_managers(team_admin(&team)?)
        .await?;
    Ok(Json(team))
}

/// Turn account managers on or off for the caller's team. Turning them off
/// revokes every pending, approved and active grant on a member's account,
/// and refuses new requests, approvals and claims for members. Team admins
/// and owners only, and never an agent's program.
#[utoipa::path(
    put,
    tag = "account-managers",
    operation_id = "set_team_account_managers",
    path = "/account-managers/team",
    request_body = SetTeamAccountManagersBody,
    responses(
        (status = 200, body = TeamAccountManagers),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all, fields(enabled = body.enabled))]
pub async fn set_team_account_managers_handler<S, Auth, E>(
    State(state): State<AccountManagerRouterState<S, Auth, E>>,
    user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    team: MacroUserTeamExtractorV2<AdminTeamRole, E, Auth>,
    headers: HeaderMap,
    Json(body): Json<SetTeamAccountManagersBody>,
) -> Result<Json<TeamAccountManagers>, AccountManagerApiError>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
    E: EntityAccessService,
{
    refuse_program(&user.authorization.user, &headers, None)?;
    let team = state
        .service
        .set_team_enabled(
            &user.authorization.user.macro_user_id,
            actor_credential(&user.authorization.user),
            team_admin(&team)?,
            body.enabled,
        )
        .await?;
    Ok(Json(team))
}

/// Path params addressing an agent teammate.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Path)]
pub struct AgentAccountManagementParams {
    /// The agent teammate's account (`macro|...`).
    #[param(value_type = String)]
    pub agent_id: MacroUserIdStr<'static>,
}

/// Request body for changing an agent teammate's account management.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetAgentAccountManagementBody {
    /// Whether the agent may manage more than one account and have its own
    /// account managed. Off, it is a single-account manager.
    pub multiple_account_management: bool,
}

/// Read an agent teammate's account management setting: whether it may
/// manage more than one account and have its own account managed, and how
/// many it manages and is managed by now. Its owner, an admin of its team,
/// and the agent itself may read it.
#[utoipa::path(
    get,
    tag = "account-managers",
    operation_id = "get_agent_account_management",
    path = "/account-managers/agents/{agent_id}",
    params(AgentAccountManagementParams),
    responses(
        (status = 200, body = AgentAccountManagement),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_agent_account_management_handler<S, Auth, E>(
    State(state): State<AccountManagerRouterState<S, Auth, E>>,
    user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    Path(params): Path<AgentAccountManagementParams>,
) -> Result<Json<AgentAccountManagement>, AccountManagerApiError>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
    E: EntityAccessService,
{
    let setting = state
        .service
        .account_management(&user.authorization.user.macro_user_id, &params.agent_id)
        .await?;
    Ok(Json(setting))
}

/// Turn an agent teammate's multiple account management on or off. Off (the
/// default), the agent manages at most one account and its own account can't
/// be managed; on, it may manage any number and be managed. Only its owner or
/// an admin of its team, never the agent or a program. Turning it off is
/// refused (409) while the agent manages more than one account or is managed;
/// the message says what to revoke first.
#[utoipa::path(
    put,
    tag = "account-managers",
    operation_id = "set_agent_account_management",
    path = "/account-managers/agents/{agent_id}",
    params(AgentAccountManagementParams),
    request_body = SetAgentAccountManagementBody,
    responses(
        (status = 200, body = AgentAccountManagement),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all, fields(enabled = body.multiple_account_management))]
pub async fn set_agent_account_management_handler<S, Auth, E>(
    State(state): State<AccountManagerRouterState<S, Auth, E>>,
    user: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    Path(params): Path<AgentAccountManagementParams>,
    headers: HeaderMap,
    Json(body): Json<SetAgentAccountManagementBody>,
) -> Result<Json<AgentAccountManagement>, AccountManagerApiError>
where
    S: AccountManagerService,
    Auth: MacroAuthorizationService,
    E: EntityAccessService,
{
    // Letting an agent manage many accounts, or be managed, is a person's
    // decision: never an agent's program.
    refuse_program(&user.authorization.user, &headers, None)?;
    let setting = state
        .service
        .set_multiple_account_management(
            &user.authorization.user.macro_user_id,
            actor_credential(&user.authorization.user),
            &params.agent_id,
            body.multiple_account_management,
        )
        .await?;
    Ok(Json(setting))
}

/// HTTP response mapping for account manager use-case errors.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct AccountManagerApiError(#[from] AccountManagerError);

impl IntoResponse for AccountManagerApiError {
    fn into_response(self) -> axum::response::Response {
        let Self(error) = self;
        let status_code = match &error {
            AccountManagerError::NotFound => StatusCode::NOT_FOUND,
            AccountManagerError::Forbidden(_) => StatusCode::FORBIDDEN,
            AccountManagerError::RateLimited(_) => StatusCode::TOO_MANY_REQUESTS,
            AccountManagerError::Conflict(_) | AccountManagerError::InUse(_) => {
                StatusCode::CONFLICT
            }
            AccountManagerError::BadRequest(_) => StatusCode::BAD_REQUEST,
            AccountManagerError::Gone(_) => StatusCode::GONE,
            AccountManagerError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };

        let message = match &error {
            AccountManagerError::Internal(_) => {
                tracing::error!(error=?error, "account manager internal server error");
                "internal server error".to_string()
            }
            error => error.to_string(),
        };

        (
            status_code,
            Json(ErrorResponse {
                message: message.into(),
            }),
        )
            .into_response()
    }
}
