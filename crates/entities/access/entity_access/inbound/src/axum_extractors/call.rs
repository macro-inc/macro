//! Call access extractors.
//!
//! Resolves a durable call entity, checks channel
//! membership, and exposes the call's `share_permission_id` for downstream handlers.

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
use tracing::Level;
use uuid::Uuid;
use {
    macro_authorization_core::models::MacroAuthorization,
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::AnyPrincipal,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::OptionalMacroAuthorizationExtractor,
};

use super::{ExtractorError, bot::generate_bot_entity_access_receipt};
use entity_access_core::{
    models::{Entity, EntityAccessAuth, EntityAccessReceipt, EntityType, RequiredPermission},
    ports::EntityAccessService,
};

#[derive(Debug, serde::Deserialize)]
struct CallAccessParams {
    call_id: String,
}

#[derive(Debug, serde::Deserialize)]
struct CallWithChannelIdAccessParams {
    channel_id: String,
}

/// Validates that the user satisfies the required permission for the channel
/// that a call belongs to, using a `call_id` path parameter.
///
/// Resolves the durable call entity, then checks the user's channel membership
/// or the call's entity access when it has no channel.
///
/// Type parameter `T` specifies the required permission marker.
/// Type parameter `Svc` is the entity access service implementation.
/// Type parameter `Auth` is the authorization service implementation.
#[derive(Debug)]
pub struct CallAccessLevelExtractor<T: RequiredPermission, Svc, Auth> {
    /// The entity access receipt for the call.
    pub entity_access_receipt: EntityAccessReceipt<T>,
    /// The call's share permission ID.
    pub share_permission_id: String,
    /// The channel ID, absent for standalone calls.
    pub channel_id: Option<Uuid>,
    _marker: PhantomData<(T, Svc, Auth)>,
}

impl<T, S, Svc, Auth> FromRequestParts<S> for CallAccessLevelExtractor<T, Svc, Auth>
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
            super::account_manager::entity_scopes(EntityType::Call),
        )?;

        let Path(CallAccessParams { call_id }) = parts
            .extract::<Path<CallAccessParams>>()
            .await
            .map_err(|_| ExtractorError::BadRequest("missing call_id path parameter"))?;

        let call_id_uuid = Uuid::parse_str(&call_id)
            .map_err(|_| ExtractorError::BadRequest("invalid call_id format"))?;

        let call_info = service
            .get_call_channel(&call_id_uuid)
            .await
            .map_err(ExtractorError::from)?
            .ok_or(ExtractorError::NotFound("call not found"))?;

        if let Some(MacroAuthorization::Bot(authentication)) = authorization.authorization.as_ref()
        {
            let entity_access_receipt = generate_bot_entity_access_receipt::<T>(
                service.as_ref(),
                authentication,
                &call_id,
                EntityType::Call,
            )
            .await?;

            return Ok(Self {
                entity_access_receipt,
                share_permission_id: call_info.share_permission_id,
                channel_id: call_info.channel_id,
                _marker: PhantomData,
            });
        }

        let is_internal_access = authorization
            .authorization
            .as_ref()
            .is_some_and(MacroAuthorization::is_internal);
        let macro_user_id = authorization
            .authorization
            .as_ref()
            .and_then(MacroAuthorization::acting_user)
            .map(|user| user.macro_user_id.clone());

        if macro_user_id.is_none() && is_internal_access {
            return Ok(Self {
                entity_access_receipt: EntityAccessReceipt::dangerously_from_authenticated_internal(
                    InternalAccessTarget::Call { call_id },
                ),
                share_permission_id: call_info.share_permission_id,
                channel_id: call_info.channel_id,
                _marker: PhantomData,
            });
        }

        let Some(macro_user_id) = macro_user_id else {
            return Err(ExtractorError::Unauthorized);
        };

        let permission = service
            .get_entity_permission(Some(&macro_user_id), &call_id, EntityType::Call, None)
            .await
            .map_err(ExtractorError::from)?;

        Ok(Self {
            entity_access_receipt: EntityAccessReceipt::try_new(
                EntityAccessAuth::Authenticated(macro_user_id),
                Entity {
                    entity_id: call_id,
                    entity_type: EntityType::Call,
                },
                permission,
            )?,
            share_permission_id: call_info.share_permission_id,
            channel_id: call_info.channel_id,
            _marker: PhantomData,
        })
    }
}

/// Validates that the user satisfies the required permission for a call's channel,
/// using a `channel_id` path parameter.
///
/// Resolves the call from both `calls` (active) and `call_records` (archived)
/// tables by channel ID, then checks the user's channel membership.
///
/// Type parameter `T` specifies the required permission marker.
/// Type parameter `Svc` is the entity access service implementation.
/// Type parameter `Auth` is the authorization service implementation.
#[derive(Debug)]
pub struct CallWithChannelIdAccessLevelExtractor<T: RequiredPermission, Svc, Auth> {
    /// The entity access receipt (entity is the channel the call belongs to).
    pub entity_access_receipt: EntityAccessReceipt<T>,
    /// The call's share permission ID.
    pub share_permission_id: String,
    /// The channel ID.
    pub channel_id: Uuid,
    _marker: PhantomData<(T, Svc, Auth)>,
}

impl<T, S, Svc, Auth> FromRequestParts<S> for CallWithChannelIdAccessLevelExtractor<T, Svc, Auth>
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
            super::account_manager::entity_scopes(EntityType::Call),
        )?;

        let Path(CallWithChannelIdAccessParams { channel_id }) = parts
            .extract::<Path<CallWithChannelIdAccessParams>>()
            .await
            .map_err(|_| ExtractorError::BadRequest("missing channel_id path parameter"))?;

        let channel_id_uuid = Uuid::parse_str(&channel_id)
            .map_err(|_| ExtractorError::BadRequest("invalid channel_id format"))?;

        let call_info = service
            .get_call_channel_by_channel_id(&channel_id_uuid)
            .await
            .map_err(ExtractorError::from)?
            .ok_or(ExtractorError::NotFound("call not found for channel"))?;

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
                share_permission_id: call_info.share_permission_id,
                channel_id: channel_id_uuid,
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
                share_permission_id: call_info.share_permission_id,
                channel_id: channel_id_uuid,
                _marker: PhantomData,
            });
        }

        let Some(macro_user_id) = macro_user_id else {
            return Err(ExtractorError::Unauthorized);
        };

        let user_org_id = user_context.organization_id.map(i64::from);

        let permission = service
            .get_entity_permission(
                Some(&macro_user_id),
                &channel_id,
                EntityType::Channel,
                user_org_id,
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
            share_permission_id: call_info.share_permission_id,
            channel_id: channel_id_uuid,
            _marker: PhantomData,
        })
    }
}
