//! Thin own-member API over the contribution policy service.
use super::CrmHttpError;

use super::CrmRouterState;
use axum::{
    Json, RequestPartsExt, Router,
    extract::{
        DefaultBodyLimit, FromRef, FromRequestParts, Query, State, rejection::JsonRejection,
    },
    http::request::Parts,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use axum::{extract::Path, http::StatusCode};
use crm_core::email_correspondents::EmailCorrespondents;
use crm_core::email_policy_preview::*;
use crm_core::{
    auth::CrmTeamReceipt,
    email_policy_api::*,
    email_rules::{EmailPolicyActorKind, EmailRuleSet},
    model::CrmError,
    service::CrmService,
};
use std::{marker::PhantomData, sync::Arc};
use uuid::Uuid;
use {
    entity_access_core::models::MemberTeamRole, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::user_team_receipt,
};
use {
    macro_authorization_core::models::MacroAuthorization,
    macro_authorization_core::models::MacroUserAuthentication,
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState, macro_authorization_inbound::UserOnly,
};

/// Authenticated user, verified provenance and the standard team capability.
/// There is no path/body member selector and no administrator override.
pub struct OwnEmailPolicyAccess<Eas, Auth> {
    access: CrmTeamReceipt<MemberTeamRole>,
    actor: EmailPolicyActor,
    marker: PhantomData<fn() -> (Eas, Auth)>,
}

impl<S, Eas, Auth> FromRequestParts<S> for OwnEmailPolicyAccess<Eas, Auth>
where
    S: Send + Sync + 'static,
    Arc<Eas>: FromRef<S>,
    MacroAuthorizationState<Auth>: FromRef<S>,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let authentication: MacroAuthorizationExtractor<Auth, UserOnly> = parts
            .extract_with_state(state)
            .await
            .map_err(IntoResponse::into_response)?;
        let user = authentication.authorization;
        let service = Arc::<Eas>::from_ref(state);
        let receipt =
            user_team_receipt::<MemberTeamRole, Eas>(service.as_ref(), user.macro_user_id.clone())
                .await
                .map_err(IntoResponse::into_response)?
                .ok_or_else(|| CrmHttpError::from(CrmError::AccessDenied).into_response())?;
        Ok(Self {
            access: CrmTeamReceipt::from_team_receipt(receipt)
                .map_err(|error| CrmHttpError::from(error).into_response())?,
            actor: user_actor(&user),
            marker: PhantomData,
        })
    }
}

/// Who a user's request acts as in the sharing history: the member in their
/// own session, an agent, or anything else (API keys, routines) as the API.
fn user_actor(user: &MacroUserAuthentication) -> EmailPolicyActor {
    let kind = if user.agent_id.is_some() {
        EmailPolicyActorKind::Agent
    } else if user.is_human_session() && user.routine_id.is_none() {
        EmailPolicyActorKind::Member
    } else {
        EmailPolicyActorKind::Api
    };
    EmailPolicyActor {
        kind,
        agent_id: user.agent_id.map(|id| id.as_uuid()),
        session_id: agent_attribution::context::current_session(),
        may_share: agent_attribution::context::may_share(),
    }
}

/// [`user_actor`] for any principal: one that is not a directly
/// authenticated user, such as a service acting for one, acts as the API.
pub(super) fn principal_actor(authorization: &MacroAuthorization) -> EmailPolicyActor {
    match authorization {
        MacroAuthorization::User(user) => user_actor(user),
        MacroAuthorization::Bot(_)
        | MacroAuthorization::Harness(_)
        | MacroAuthorization::Internal(_) => EmailPolicyActor {
            kind: EmailPolicyActorKind::Api,
            agent_id: None,
            session_id: agent_attribution::context::current_session(),
            may_share: agent_attribution::context::may_share(),
        },
    }
}

/// Optional mailbox selector for policy inspection, validation, revisions and previews.
#[derive(serde::Deserialize, utoipa::IntoParams)]
pub struct EmailPolicyMailboxQuery {
    /// Target mailbox (`email_links.id`); omit for the caller's primary mailbox.
    pub link_id: Option<Uuid>,
}

/// Owner-only history cursor.
#[derive(serde::Deserialize, utoipa::IntoParams)]
pub struct EmailPolicyHistoryQuery {
    /// Exclusive audit event cursor; pages contain at most fifty events.
    pub before: Option<Uuid>,
    /// Target mailbox (`email_links.id`); omit for the acting member's own history.
    pub link_id: Option<Uuid>,
}

fn merge_query_link_id(
    query_link_id: Option<Uuid>,
    body_link_id: Option<Uuid>,
) -> Result<Option<Uuid>, CrmHttpError> {
    match (query_link_id, body_link_id) {
        (Some(q), Some(b)) if q != b => Err(CrmHttpError::from(CrmError::InvalidRequest(
            "query link_id does not match request body link_id".into(),
        ))),
        (q, b) => Ok(b.or(q)),
    }
}

/// Read sharing state without initializing consent or scheduling work.
#[utoipa::path(get,path="/crm/email-privacy/policy",operation_id="get_crm_email_policy",params(EmailPolicyMailboxQuery),responses((status=200,body=EmailPolicyView)))]
pub async fn get_handler<
    C: CrmService + EmailPolicyService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: OwnEmailPolicyAccess<Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Query(query): Query<EmailPolicyMailboxQuery>,
) -> Result<Json<EmailPolicyView>, CrmHttpError> {
    Ok(Json(
        state
            .service
            .email_policy(&access.access, query.link_id)
            .await?,
    ))
}

/// Direct member/agent activation with CAS, idempotency and verified audit.
#[utoipa::path(put,path="/crm/email-privacy/policy",operation_id="update_crm_email_policy",params(EmailPolicyMailboxQuery),request_body=EmailPolicyCommand,responses((status=200,body=EmailPolicyOutcome),(status=409,description="Consent changed; inspect before deciding again")))]
pub async fn update_handler<
    C: CrmService + EmailPolicyService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: OwnEmailPolicyAccess<Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Query(query): Query<EmailPolicyMailboxQuery>,
    Json(mut command): Json<EmailPolicyCommand>,
) -> Result<Json<EmailPolicyOutcome>, CrmHttpError> {
    command.link_id = merge_query_link_id(query.link_id, command.link_id)?;
    let result = state
        .service
        .change_email_policy(&access.access, access.actor, command)
        .await;
    if matches!(result, Err(CrmError::EmailPolicySharingRefused)) {
        let _ = agent_attribution::context::refuse_sharing(true);
    }
    Ok(Json(result?))
}

/// A body that does not parse as a rule set is refused like any other invalid
/// rule, with a 400 and the parser's message, instead of the extractor's 422.
fn invalid_rules(rejection: JsonRejection) -> Response {
    let (JsonRejection::JsonDataError(_) | JsonRejection::JsonSyntaxError(_)) = &rejection else {
        return rejection.into_response();
    };
    let detail = std::error::Error::source(&rejection)
        .map_or_else(|| rejection.body_text(), ToString::to_string);
    CrmHttpError::from(CrmError::InvalidRequest(format!(
        "invalid email rules: {detail}"
    )))
    .into_response()
}

/// Canonicalize and authorize a definition without sharing mail.
#[utoipa::path(post,path="/crm/email-privacy/policy/validate",operation_id="validate_crm_email_rules",params(EmailPolicyMailboxQuery),request_body=EmailRuleSet,responses((status=200,body=EmailRuleValidation)))]
pub async fn validate_handler<
    C: CrmService + EmailPolicyService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: OwnEmailPolicyAccess<Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Query(query): Query<EmailPolicyMailboxQuery>,
    rules: Result<Json<EmailRuleSet>, JsonRejection>,
) -> Result<Json<EmailRuleValidation>, Response> {
    let Json(rules) = rules.map_err(invalid_rules)?;
    state
        .service
        .validate_email_rules(&access.access, query.link_id, rules)
        .await
        .map(Json)
        .map_err(|error| CrmHttpError::from(error).into_response())
}

/// Rank the mailbox's recent correspondents by domain, to choose what to share.
#[utoipa::path(get,path="/crm/email-privacy/policy/correspondents",operation_id="list_crm_email_correspondents",params(EmailPolicyMailboxQuery),responses((status=200,body=EmailCorrespondents),(status=503,description="The read ran past its deadline; try again")))]
pub async fn correspondents_handler<
    C: CrmService + EmailPolicyService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: OwnEmailPolicyAccess<Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Query(query): Query<EmailPolicyMailboxQuery>,
) -> Result<Json<EmailCorrespondents>, CrmHttpError> {
    Ok(Json(
        state
            .service
            .email_correspondents(&access.access, query.link_id)
            .await?,
    ))
}

/// Read only the acting member's (or targeted shared inbox's) audit history.
#[utoipa::path(get,path="/crm/email-privacy/policy/history",operation_id="list_crm_email_policy_history",params(EmailPolicyHistoryQuery),responses((status=200,body=EmailPolicyHistory)))]
pub async fn history_handler<
    C: CrmService + EmailPolicyService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: OwnEmailPolicyAccess<Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Query(query): Query<EmailPolicyHistoryQuery>,
) -> Result<Json<EmailPolicyHistory>, CrmHttpError> {
    Ok(Json(
        state
            .service
            .email_policy_history(&access.access, query.link_id, query.before)
            .await?,
    ))
}

pub(super) fn routes<C, St, Eas, Auth>() -> Router<CrmRouterState<C, St, Eas, Auth>>
where
    C: CrmService + EmailPolicyService + EmailPreviewService,
    St: Send + Sync + 'static,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    Router::new()
        .route(
            "/email-privacy/policy",
            get(get_handler::<C, St, Eas, Auth>).put(update_handler::<C, St, Eas, Auth>),
        )
        .route(
            "/email-privacy/policy/validate",
            post(validate_handler::<C, St, Eas, Auth>),
        )
        .route(
            "/email-privacy/policy/history",
            get(history_handler::<C, St, Eas, Auth>),
        )
        .route(
            "/email-privacy/policy/correspondents",
            get(correspondents_handler::<C, St, Eas, Auth>),
        )
        .route(
            "/email-privacy/policy/revisions/{revision}",
            get(revision_handler::<C, St, Eas, Auth>),
        )
        .route(
            "/email-privacy/policy/preview",
            get(preview_handler::<C, St, Eas, Auth>)
                .post(start_preview_handler::<C, St, Eas, Auth>),
        )
        .route(
            "/email-privacy/policy/preview/{preview_id}",
            axum::routing::delete(cancel_preview_handler::<C, St, Eas, Auth>),
        )
        // The wire envelope may include whitespace and CAS metadata; canonical
        // definitions separately enforce their exact 64 KiB storage budget.
        .layer(DefaultBodyLimit::max(128 * 1024))
}

/// Start optional count-only work; this never initializes or activates consent.
#[utoipa::path(post,path="/crm/email-privacy/policy/preview",operation_id="preview_crm_email_rules",params(EmailPolicyMailboxQuery),request_body=EmailPreviewRequest,responses((status=200,body=EmailPreviewView)))]
pub async fn start_preview_handler<
    C: CrmService + EmailPreviewService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: OwnEmailPolicyAccess<Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Query(query): Query<EmailPolicyMailboxQuery>,
    Json(mut input): Json<EmailPreviewRequest>,
) -> Result<Json<EmailPreviewView>, CrmHttpError> {
    input.link_id = merge_query_link_id(query.link_id, input.link_id)?;
    Ok(Json(
        state
            .service
            .preview_email_rules(&access.access, input)
            .await?,
    ))
}
/// Inspect the current count preview; no email content is returned.
#[utoipa::path(get,path="/crm/email-privacy/policy/preview",operation_id="get_crm_email_rule_preview",params(EmailPolicyMailboxQuery),responses((status=200,body=Option<EmailPreviewView>)))]
pub async fn preview_handler<
    C: CrmService + EmailPreviewService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: OwnEmailPolicyAccess<Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Query(query): Query<EmailPolicyMailboxQuery>,
) -> Result<Json<Option<EmailPreviewView>>, CrmHttpError> {
    Ok(Json(
        state
            .service
            .email_rule_preview(&access.access, query.link_id)
            .await?,
    ))
}
/// Cancel the current named preview, including while rollout is off.
#[utoipa::path(delete,path="/crm/email-privacy/policy/preview/{preview_id}",operation_id="cancel_crm_email_rule_preview",params(("preview_id"=Uuid,Path), EmailPolicyMailboxQuery),responses((status=204)))]
pub async fn cancel_preview_handler<
    C: CrmService + EmailPreviewService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: OwnEmailPolicyAccess<Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Path(preview_id): Path<Uuid>,
    Query(query): Query<EmailPolicyMailboxQuery>,
) -> Result<StatusCode, CrmHttpError> {
    state
        .service
        .cancel_email_rule_preview(&access.access, query.link_id, preview_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Fetch one saved definition, independently of live CRM viewing permission.
#[utoipa::path(get,path="/crm/email-privacy/policy/revisions/{revision}",operation_id="get_crm_email_rule_revision",params(("revision"=i64,Path), EmailPolicyMailboxQuery),responses((status=200,body=Option<EmailPolicyRevision>)))]
pub async fn revision_handler<
    C: CrmService + EmailPolicyService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: OwnEmailPolicyAccess<Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Path(revision): Path<i64>,
    Query(query): Query<EmailPolicyMailboxQuery>,
) -> Result<Json<Option<EmailPolicyRevision>>, CrmHttpError> {
    Ok(Json(
        state
            .service
            .email_policy_revision(&access.access, query.link_id, revision)
            .await?,
    ))
}
