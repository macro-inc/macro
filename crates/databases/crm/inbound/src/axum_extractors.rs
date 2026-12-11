//! Axum extractors specific to the CRM domain.
//!
//! These live in the `crm` crate rather than `entity_access` because
//! they mint CRM-domain capability tokens ([`crm_core::auth`]) —
//! and the comment extractor additionally crosses the [`CrmService`]
//! boundary (comment → owning entity). `entity_access` deliberately
//! knows nothing about CRM models, so the CRM-typed extractors and the
//! receipts they produce are the trusted seam that lives here.

#[cfg(test)]
pub(crate) mod test;

use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::Arc;

use axum::{
    RequestPartsExt,
    extract::{FromRef, FromRequestParts, Path},
    http::{HeaderMap, request::Parts},
};
use uuid::Uuid;
use {
    entity_access_core::models::EntityType, entity_access_core::models::RequiredPermission,
    entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::ExtractorError,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::UserOrInternal,
    macro_authorization_inbound::{
        UserOrInternalAuthorization, UserOrInternalCaller, is_program_run,
    },
};

use crm_core::auth::{CrmCompanyReceipt, CrmContactReceipt};

/// Validates that the user satisfies the required permission for a CRM
/// company and mints a [`CrmCompanyReceipt`] for downstream service calls.
/// The acting user is authenticated through the authorization service in
/// router state, supporting direct credentials and internal service callers.
///
/// Access derives from the caller's role on the owning team: team owners
/// get `Owner`, admins and members get `Edit`. Hidden companies are
/// invisible to plain members — the extractor returns `Unauthorized` rather
/// than leak existence. The caller's team role rides along in the receipt
/// so the service can gate hidden-row visibility and governance mutations
/// on admin/owner.
///
/// Reads `company_id` from the path. The access check resolves the company's
/// owning `team_id` from the same ownership row and bundles it into the
/// receipt, so the service scopes its queries by the entity's team rather
/// than the caller's default team.
///
/// A merged company's old id names the company it was merged into, and the
/// receipt is for that company: handlers act on the receipt's id, not the
/// path's.
#[derive(Debug)]
pub struct CrmCompanyAccessLevelExtractor<T: RequiredPermission, Svc, Auth> {
    /// Capability token authorizing CRM company service calls.
    pub receipt: CrmCompanyReceipt<T>,
    /// Whether a program or a service sent the request ([`by_program`]).
    pub by_program: bool,
    _marker: PhantomData<(T, Svc, Auth)>,
}

impl<T, S, Svc, Auth> FromRequestParts<S> for CrmCompanyAccessLevelExtractor<T, Svc, Auth>
where
    T: RequiredPermission,
    Arc<Svc>: FromRef<S>,
    MacroAuthorizationState<Auth>: FromRef<S>,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    S: Send + Sync + 'static,
{
    type Rejection = ExtractorError;

    #[tracing::instrument(err, skip(state, parts))]
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let service = <Arc<Svc>>::from_ref(state);

        let Path(path_params): Path<HashMap<String, String>> = parts
            .extract()
            .await
            .map_err(|_| ExtractorError::BadRequest("missing company_id path parameter"))?;
        let requested_id = extract_company_id(&path_params)?.to_string();

        let authorization =
            MacroAuthorizationExtractor::<Auth, UserOrInternal>::from_request_parts(parts, state)
                .await
                .map_err(ExtractorError::from)?;
        let macro_user_id = authorization.authorization.user.macro_user_id.clone();
        let by_program = by_program(&authorization.authorization, &parts.headers);

        let receipt = CrmCompanyReceipt::for_user(&*service, macro_user_id, requested_id)
            .await
            .map_err(|error| ExtractorError::from(error.into_access_error()))?;

        Ok(Self {
            receipt,
            by_program,
            _marker: PhantomData,
        })
    }
}

/// Validates that the user satisfies the required permission for a CRM
/// contact and mints a [`CrmContactReceipt`] for downstream service calls.
/// The acting user is authenticated through the authorization service in
/// router state, supporting direct credentials and internal service callers.
///
/// Access derives from the caller's role on the team that owns the
/// contact's parent company, with the same role-to-level mapping as
/// [`CrmCompanyAccessLevelExtractor`]. Hidden contacts (or contacts whose
/// parent company is hidden) are invisible to plain members.
///
/// Reads `contact_id` from the path. The access check resolves the contact's
/// owning `team_id` (its parent company's team) from the same ownership row
/// and bundles it into the receipt.
///
/// A merged contact's old id names the contact it was merged into, and the
/// receipt is for that contact: handlers act on the receipt's id, not the
/// path's.
#[derive(Debug)]
pub struct CrmContactAccessLevelExtractor<T: RequiredPermission, Svc, Auth> {
    /// Capability token authorizing CRM contact service calls.
    pub receipt: CrmContactReceipt<T>,
    /// Whether a program or a service sent the request ([`by_program`]).
    pub by_program: bool,
    _marker: PhantomData<(T, Svc, Auth)>,
}

impl<T, S, Svc, Auth> FromRequestParts<S> for CrmContactAccessLevelExtractor<T, Svc, Auth>
where
    T: RequiredPermission,
    Arc<Svc>: FromRef<S>,
    MacroAuthorizationState<Auth>: FromRef<S>,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    S: Send + Sync + 'static,
{
    type Rejection = ExtractorError;

    #[tracing::instrument(err, skip(state, parts))]
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let service = <Arc<Svc>>::from_ref(state);

        let Path(path_params): Path<HashMap<String, String>> = parts
            .extract()
            .await
            .map_err(|_| ExtractorError::BadRequest("missing contact_id path parameter"))?;
        let requested_id = extract_contact_id(&path_params)?.to_string();

        let authorization =
            MacroAuthorizationExtractor::<Auth, UserOrInternal>::from_request_parts(parts, state)
                .await
                .map_err(ExtractorError::from)?;
        let macro_user_id = authorization.authorization.user.macro_user_id.clone();
        let by_program = by_program(&authorization.authorization, &parts.headers);

        let contact_id = service
            .current_entity_id(&requested_id, EntityType::CrmContact)
            .await
            .map_err(ExtractorError::from)?;
        let receipt = CrmContactReceipt::for_user(&*service, macro_user_id, contact_id)
            .await
            .map_err(|error| ExtractorError::from(error.into_access_error()))?;

        Ok(Self {
            receipt,
            by_program,
            _marker: PhantomData,
        })
    }
}

/// Whether a program or a service sent the request ([`by_program`]), for a
/// route whose access check is the caller's team role. A credential that
/// isn't a user's or an internal service's, such as a bot's, counts as a
/// program.
#[derive(Debug)]
pub struct CrmRequestSender<Auth> {
    /// Whether a program or a service sent the request.
    pub by_program: bool,
    _marker: PhantomData<Auth>,
}

impl<S, Auth> FromRequestParts<S> for CrmRequestSender<Auth>
where
    MacroAuthorizationState<Auth>: FromRef<S>,
    Auth: MacroAuthorizationService,
    S: Send + Sync + 'static,
{
    type Rejection = std::convert::Infallible;

    #[tracing::instrument(skip(state, parts))]
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let by_program =
            MacroAuthorizationExtractor::<Auth, UserOrInternal>::from_request_parts(parts, state)
                .await
                .map_or(true, |authorization| {
                    by_program(&authorization.authorization, &parts.headers)
                });
        Ok(Self {
            by_program,
            _marker: PhantomData,
        })
    }
}

/// Whether anything but the person's own session sent the request: any
/// program [`is_program_run`] counts (an agent, a routine, an artifact's page,
/// an account manager's credential, a code-mode request), as do an API key or
/// an SDK token held by a script, and an internal service acting for the
/// person.
fn by_program(authorization: &UserOrInternalAuthorization, headers: &HeaderMap) -> bool {
    matches!(authorization.caller, UserOrInternalCaller::Internal)
        || !authorization.user.is_human_session()
        || is_program_run(authorization.user.attribution(), headers)
}

/// Run `work` as a program's when one sent the request, so the private-records
/// gate treats it as one even when no signed credential says so.
pub(crate) async fn as_sender<F: std::future::Future>(by_program: bool, work: F) -> F::Output {
    if by_program {
        agent_attribution::context::as_program(work).await
    } else {
        work.await
    }
}

fn extract_company_id(path_params: &HashMap<String, String>) -> Result<Uuid, ExtractorError> {
    let raw_id = path_params
        .get("company_id")
        .ok_or(ExtractorError::BadRequest(
            "missing company_id path parameter",
        ))?;
    Uuid::parse_str(raw_id).map_err(|_| ExtractorError::BadRequest("invalid CRM company ID format"))
}

fn extract_contact_id(path_params: &HashMap<String, String>) -> Result<Uuid, ExtractorError> {
    let raw_id = path_params
        .get("contact_id")
        .ok_or(ExtractorError::BadRequest(
            "missing contact_id path parameter",
        ))?;
    Uuid::parse_str(raw_id).map_err(|_| ExtractorError::BadRequest("invalid CRM contact ID format"))
}
