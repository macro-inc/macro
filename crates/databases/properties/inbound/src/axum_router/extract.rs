//! Axum extractors that mint entity access receipts for properties routes.
//!
//! Routes with `{entity_type}/{entity_id}` path parameters use these to
//! perform the access check before the handler body runs; the handler then
//! passes the minted receipt into the domain service, whose entity-scoped
//! methods only accept receipts.

use std::borrow::Cow;

use axum::{
    RequestPartsExt,
    extract::{FromRequestParts, Path},
    http::StatusCode,
    http::request::Parts,
    response::{IntoResponse, Response},
};
use entity_access_core::ports::EntityAccessService;
use macro_user_id::user_id::MacroUserIdStr;
use properties_types::api::PropertyTargetEntityType;
use {
    entity_access_core::models::AccessLevel, entity_access_core::models::BotAccessScope,
    entity_access_core::models::EditAccessLevel, entity_access_core::models::Entity,
    entity_access_core::models::EntityAccessAuth, entity_access_core::models::EntityAccessReceipt,
    entity_access_core::models::EntityPermission,
    entity_access_core::models::EntityType as AccessEntityType,
    entity_access_core::models::RequiredPermission, entity_access_core::models::ViewAccessLevel,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationRejection,
    macro_authorization_inbound::OptionalMacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
    macro_authorization_inbound::UserOrInternalService,
};

use super::{PropertiesRouterState, properties_err_status};
use properties_core::error::PropertiesErr;
use properties_core::model::{EditReceipt, ViewReceipt};
use properties_core::service::PropertiesService;

/// Path parameters for entity-scoped properties routes.
#[derive(serde::Deserialize)]
struct EntityPathParams {
    entity_type: PropertyTargetEntityType,
    entity_id: String,
}

/// Rejection for the receipt extractors.
#[derive(Debug, thiserror::Error)]
pub enum ReceiptRejection {
    /// Request authorization failed.
    #[error("{message}")]
    Authorization {
        /// HTTP status returned by the authorization extractor.
        status: StatusCode,
        /// Error message returned by the authorization extractor.
        message: Cow<'static, str>,
    },
    /// The path is missing or has invalid entity parameters.
    #[error("{0}")]
    BadRequest(&'static str),
    /// Minting failed (no access, or the permission backend failed).
    #[error(transparent)]
    Properties(#[from] PropertiesErr),
}

impl From<MacroAuthorizationRejection> for ReceiptRejection {
    fn from(MacroAuthorizationRejection { status, message }: MacroAuthorizationRejection) -> Self {
        Self::Authorization { status, message }
    }
}

impl IntoResponse for ReceiptRejection {
    fn into_response(self) -> Response {
        let status_code = match &self {
            ReceiptRejection::Authorization { status, .. } => *status,
            ReceiptRejection::BadRequest(_) => StatusCode::BAD_REQUEST,
            ReceiptRejection::Properties(e) => properties_err_status(e),
        };

        if status_code.is_server_error() {
            tracing::error!(
                error = ?self,
                error_type = "ReceiptRejection",
                "Internal server error"
            );
        }

        (status_code, self.to_string()).into_response()
    }
}

/// Convert the target-only transport enum to a canonical access entity type.
pub(crate) fn target_entity_type(entity_type: PropertyTargetEntityType) -> AccessEntityType {
    match entity_type {
        PropertyTargetEntityType::CallRecord => AccessEntityType::Call,
        PropertyTargetEntityType::Channel => AccessEntityType::Channel,
        PropertyTargetEntityType::Chat => AccessEntityType::Chat,
        PropertyTargetEntityType::Company => AccessEntityType::CrmCompany,
        PropertyTargetEntityType::Contact => AccessEntityType::CrmContact,
        PropertyTargetEntityType::DatabaseRow => AccessEntityType::DatabaseRow,
        PropertyTargetEntityType::Document => AccessEntityType::Document,
        PropertyTargetEntityType::Project => AccessEntityType::Project,
        PropertyTargetEntityType::Initiative => AccessEntityType::Initiative,
        PropertyTargetEntityType::Thread => AccessEntityType::EmailThread,
        PropertyTargetEntityType::User => AccessEntityType::User,
    }
}

pub(crate) async fn mint_authenticated_receipt<T, A>(
    entity_access_service: &A,
    user_id: &MacroUserIdStr<'_>,
    entity_id: &str,
    entity_type: AccessEntityType,
) -> Result<EntityAccessReceipt<T>, PropertiesErr>
where
    T: RequiredPermission,
    A: EntityAccessService,
{
    let receipt = entity_access_service
        .generate_entity_access_receipt::<T>(user_id, None, entity_id, entity_type)
        .await
        .map_err(|_| PropertiesErr::PermissionDenied)?;

    Ok(receipt)
}

pub(crate) async fn mint_view_receipt<A>(
    entity_access_service: &A,
    user_id: Option<&MacroUserIdStr<'_>>,
    entity_id: &str,
    entity_type: AccessEntityType,
) -> Result<ViewReceipt, PropertiesErr>
where
    A: EntityAccessService,
{
    if let Some(user_id) = user_id {
        return mint_authenticated_receipt::<ViewAccessLevel, A>(
            entity_access_service,
            user_id,
            entity_id,
            entity_type,
        )
        .await;
    }

    let access_level = entity_access_service
        .check_public_access(entity_id, entity_type, AccessLevel::View)
        .await
        .map_err(|_| PropertiesErr::PermissionDenied)?;
    let receipt = EntityAccessReceipt::try_new(
        EntityAccessAuth::Unauthenticated,
        Entity {
            entity_id: entity_id.to_string(),
            entity_type,
        },
        EntityPermission::AccessLevel { access_level },
    )
    .map_err(|_| PropertiesErr::PermissionDenied)?;

    Ok(receipt)
}

/// The id of the entity the path names now, which for a merged company's or
/// contact's old id is the record it was merged into. Grants nothing.
async fn current_entity_id<A>(
    entity_access_service: &A,
    params: &EntityPathParams,
) -> Result<String, PropertiesErr>
where
    A: EntityAccessService,
{
    entity_access_service
        .current_entity_id(&params.entity_id, target_entity_type(params.entity_type))
        .await
        .map_err(|_| PropertiesErr::PermissionDenied)
}

async fn entity_path_params(parts: &mut Parts) -> Result<EntityPathParams, ReceiptRejection> {
    let Path(params): Path<EntityPathParams> = parts.extract().await.map_err(|_| {
        ReceiptRejection::BadRequest("Missing or invalid entity_type / entity_id in path")
    })?;
    Ok(params)
}

/// Mints a [`ViewReceipt`] for the `{entity_type}/{entity_id}` in the route.
/// Allows anonymous callers, for publicly shared entities.
pub struct ViewReceiptExtractor(pub ViewReceipt);

impl<S, A, Auth> FromRequestParts<PropertiesRouterState<S, A, Auth>> for ViewReceiptExtractor
where
    S: PropertiesService,
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    type Rejection = ReceiptRejection;

    #[tracing::instrument(err, skip(parts, state))]
    async fn from_request_parts(
        parts: &mut Parts,
        state: &PropertiesRouterState<S, A, Auth>,
    ) -> Result<Self, Self::Rejection> {
        let params = entity_path_params(parts).await?;

        let authorization = parts
            .extract_with_state::<
                OptionalMacroAuthorizationExtractor<Auth, UserOrInternalService>,
                _,
            >(state)
            .await
            .map_err(ReceiptRejection::from)?;
        let user = authorization
            .authorization
            .as_ref()
            .and_then(|authorization| authorization.acting_user())
            .map(|user| user.macro_user_id.clone());

        let entity_id = current_entity_id(state.entity_access_service.as_ref(), &params).await?;
        let receipt = mint_view_receipt(
            state.entity_access_service.as_ref(),
            user.as_ref(),
            &entity_id,
            target_entity_type(params.entity_type),
        )
        .await?;

        Ok(Self(receipt))
    }
}

/// Mints an [`EditReceipt`] for the `{entity_type}/{entity_id}` in the route.
/// Requires an authenticated user.
pub struct EditReceiptExtractor(pub EditReceipt);

impl<S, A, Auth> FromRequestParts<PropertiesRouterState<S, A, Auth>> for EditReceiptExtractor
where
    S: PropertiesService,
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    type Rejection = ReceiptRejection;

    #[tracing::instrument(err, skip(parts, state))]
    async fn from_request_parts(
        parts: &mut Parts,
        state: &PropertiesRouterState<S, A, Auth>,
    ) -> Result<Self, Self::Rejection> {
        let params = entity_path_params(parts).await?;

        let authorization = parts
            .extract_with_state::<MacroAuthorizationExtractor<Auth, UserOrInternal>, _>(state)
            .await
            .map_err(ReceiptRejection::from)?;

        let user = authorization.authorization.user;
        let entity_id = current_entity_id(state.entity_access_service.as_ref(), &params).await?;
        let entity_type = target_entity_type(params.entity_type);
        // A token signed for an agent writes as that agent on its user's
        // behalf, the way the agent's MCP tools do.
        let receipt = match user.agent_id {
            Some(agent) => state
                .entity_access_service
                .generate_bot_entity_access_receipt::<EditAccessLevel>(
                    agent,
                    BotAccessScope::user(user.macro_user_id),
                    &entity_id,
                    entity_type,
                )
                .await
                .map_err(|_| PropertiesErr::PermissionDenied)?,
            None => {
                mint_authenticated_receipt::<EditAccessLevel, A>(
                    state.entity_access_service.as_ref(),
                    &user.macro_user_id,
                    &entity_id,
                    entity_type,
                )
                .await?
            }
        };

        Ok(Self(receipt))
    }
}
