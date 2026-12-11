//! Channel access extractor.

#[cfg(test)]
mod test;

use entity_access_core::receipts::InternalAccessTarget;
use std::marker::PhantomData;
use std::sync::Arc;

use axum::{
    RequestPartsExt,
    extract::{FromRef, FromRequestParts, Path},
    http::request::Parts,
};

use super::{ExtractorError, bot::generate_bot_entity_access_receipt};
use entity_access_core::{
    models::{Entity, EntityAccessAuth, EntityAccessReceipt, EntityType, RequiredPermission},
    ports::EntityAccessService,
};
use tracing::Level;
use {
    macro_authorization_core::models::MacroAuthorization,
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::AnyPrincipal,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::OptionalMacroAuthorizationExtractor,
};
#[derive(Debug, serde::Deserialize)]
struct ChannelAccessParams {
    channel_id: String,
}

/// Authorizes a request and validates that its identity satisfies the required channel permission.
///
/// Type parameter `T` specifies the required permission marker.
/// Type parameter `Svc` is the entity access service implementation.
/// Type parameter `Auth` is the authorization service implementation.
#[derive(Debug)]
pub struct ChannelAccessLevelExtractor<T: RequiredPermission, Svc, Auth> {
    /// The entity access receipt.
    pub entity_access_receipt: EntityAccessReceipt<T>,
    _marker: PhantomData<(T, Svc, Auth)>,
}

impl<T, S, Svc, Auth> FromRequestParts<S> for ChannelAccessLevelExtractor<T, Svc, Auth>
where
    T: RequiredPermission,
    Arc<Svc>: FromRef<S>,
    Svc: EntityAccessService,
    MacroAuthorizationState<Auth>: FromRef<S>,
    Auth: MacroAuthorizationService,
    S: Send + Sync + 'static,
{
    type Rejection = ExtractorError;

    #[tracing::instrument(err(level = Level::INFO), skip(state, parts))]
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let service = <Arc<Svc>>::from_ref(state);
        let authorization =
            OptionalMacroAuthorizationExtractor::<Auth, AnyPrincipal>::from_request_parts(
                parts, state,
            )
            .await
            .map_err(ExtractorError::from)?;
        super::account_manager::refuse_out_of_scope(
            authorization.authorization.as_ref(),
            super::account_manager::entity_scopes(EntityType::Channel),
        )?;

        let Path(ChannelAccessParams { channel_id }) = parts
            .extract::<Path<ChannelAccessParams>>()
            .await
            .map_err(|_| ExtractorError::BadRequest("missing channel_id path parameter"))?;

        if let Some(MacroAuthorization::Bot(authentication)) = authorization.authorization.as_ref()
        {
            let entity_access_receipt = generate_bot_entity_access_receipt::<T>(
                service.as_ref(),
                authentication,
                &channel_id,
                EntityType::Channel,
            )
            .await?;

            return Ok(Self {
                entity_access_receipt,
                _marker: PhantomData,
            });
        }

        let is_internal_access = authorization
            .authorization
            .as_ref()
            .is_some_and(MacroAuthorization::is_internal);
        let (macro_user_id, user_context) = authorization
            .authorization
            .as_ref()
            .and_then(MacroAuthorization::acting_user)
            .map(|user| (Some(user.macro_user_id.clone()), user.user_context.clone()))
            .unwrap_or_default();

        if macro_user_id.is_none() && is_internal_access {
            return Ok(Self {
                entity_access_receipt: EntityAccessReceipt::dangerously_from_authenticated_internal(
                    InternalAccessTarget::Channel { channel_id },
                ),
                _marker: PhantomData,
            });
        }

        let Some(macro_user_id) = macro_user_id else {
            return Err(ExtractorError::Unauthorized);
        };

        let permission = service
            .get_entity_permission(
                Some(&macro_user_id),
                &channel_id,
                EntityType::Channel,
                user_context.organization_id.map(i64::from),
            )
            .await
            .map_err(ExtractorError::from)?;

        Ok(Self {
            entity_access_receipt: EntityAccessReceipt::try_new(
                EntityAccessAuth::Authenticated(macro_user_id),
                Entity {
                    entity_id: channel_id,
                    entity_type: EntityType::Channel,
                },
                permission,
            )?,
            _marker: PhantomData,
        })
    }
}
