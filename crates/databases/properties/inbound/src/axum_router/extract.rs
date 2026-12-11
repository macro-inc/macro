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
use system_properties_core::model::SystemPropertyKey;
use uuid::Uuid;
use {
    entity_access_core::models::AccessLevel, entity_access_core::models::BotAccessScope,
    entity_access_core::models::EditAccessLevel, entity_access_core::models::Entity,
    entity_access_core::models::EntityAccessAuth, entity_access_core::models::EntityAccessReceipt,
    entity_access_core::models::EntityPermission,
    entity_access_core::models::EntityType as AccessEntityType,
    entity_access_core::models::RequiredPermission, entity_access_core::models::ViewAccessLevel,
};
use {
    macro_authorization_core::models::MacroAuthorization,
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
    fn from(
        MacroAuthorizationRejection {
            status, message, ..
        }: MacroAuthorizationRejection,
    ) -> Self {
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

/// Holds an account manager to its grant's scopes for the entity the path
/// names: a property of a task needs `tasks`, of a database row `databases`.
/// A document's kind isn't known here, so either document scope reaches it.
fn refuse_out_of_scope(
    authorization: Option<&MacroAuthorization>,
    entity_type: PropertyTargetEntityType,
) -> Result<(), ReceiptRejection> {
    entity_access_inbound::axum_extractors::refuse_out_of_scope(
        authorization,
        entity_access_inbound::axum_extractors::entity_scopes(target_entity_type(entity_type)),
    )
    .map_err(|error| match error {
        entity_access_inbound::axum_extractors::ExtractorError::Authorization {
            status,
            message,
            ..
        } => ReceiptRejection::Authorization { status, message },
        _ => ReceiptRejection::Properties(PropertiesErr::PermissionDenied),
    })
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
        refuse_out_of_scope(
            authorization
                .authorization
                .as_ref()
                .and_then(|authorization| authorization.acting_user())
                .map(|user| MacroAuthorization::User(user.clone()))
                .as_ref(),
            params.entity_type,
        )?;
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
        authenticated_write_receipt::<EditAccessLevel, S, A, Auth>(parts, state)
            .await
            .map(Self)
    }
}

/// Mint an authenticated write capability without changing bot attribution.
async fn authenticated_write_receipt<T, S, A, Auth>(
    parts: &mut Parts,
    state: &PropertiesRouterState<S, A, Auth>,
) -> Result<EntityAccessReceipt<T>, ReceiptRejection>
where
    T: RequiredPermission,
    S: PropertiesService,
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let params = entity_path_params(parts).await?;

    let authorization = parts
        .extract_with_state::<MacroAuthorizationExtractor<Auth, UserOrInternal>, _>(state)
        .await
        .map_err(ReceiptRejection::from)?;
    refuse_out_of_scope(
        Some(&MacroAuthorization::User(
            authorization.authorization.user.clone(),
        )),
        params.entity_type,
    )?;

    let user = authorization.authorization.user;
    let entity_id = current_entity_id(state.entity_access_service.as_ref(), &params).await?;
    let entity_type = target_entity_type(params.entity_type);
    // A token signed for an agent writes as that agent on its user's
    // behalf, the way the agent's MCP tools do.
    let receipt = match user.agent_id {
        Some(agent) => state
            .entity_access_service
            .generate_bot_entity_access_receipt::<T>(
                agent,
                BotAccessScope::user(user.macro_user_id),
                &entity_id,
                entity_type,
            )
            .await
            .map_err(|_| PropertiesErr::PermissionDenied)?,
        None => {
            mint_authenticated_receipt::<T, A>(
                state.entity_access_service.as_ref(),
                &user.macro_user_id,
                &entity_id,
                entity_type,
            )
            .await?
        }
    };

    Ok(receipt)
}

/// The primary capability selected for a property write.
pub enum SetPropertyReceipt {
    /// Blocking modifies editable dependents through a viewable blocker.
    Blocking(ViewReceipt),
    /// Ordinary property writes require Edit on their primary entity.
    Edit(EditReceipt),
}

impl SetPropertyReceipt {
    /// The primary entity ID, for tracing only.
    pub fn entity_id(&self) -> &str {
        match self {
            Self::Blocking(access) => &access.entity().entity_id,
            Self::Edit(access) => &access.entity().entity_id,
        }
    }

    /// The primary entity type, for tracing only.
    pub fn entity_type(&self) -> AccessEntityType {
        match self {
            Self::Blocking(access) => access.entity().entity_type,
            Self::Edit(access) => access.entity().entity_type,
        }
    }
}

/// Mint the property-specific primary capability without allowing anonymous writes.
pub struct SetPropertyReceiptExtractor(pub SetPropertyReceipt);

impl<S, A, Auth> FromRequestParts<PropertiesRouterState<S, A, Auth>> for SetPropertyReceiptExtractor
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
        let Path((_, _, property_id)): Path<(PropertyTargetEntityType, String, Uuid)> = parts
            .extract()
            .await
            .map_err(|_| ReceiptRejection::BadRequest("Missing or invalid property write path"))?;
        let receipt = if property_id == SystemPropertyKey::BLOCKING_UUID {
            SetPropertyReceipt::Blocking(
                authenticated_write_receipt::<ViewAccessLevel, S, A, Auth>(parts, state).await?,
            )
        } else {
            SetPropertyReceipt::Edit(
                authenticated_write_receipt::<EditAccessLevel, S, A, Auth>(parts, state).await?,
            )
        };
        Ok(Self(receipt))
    }
}
