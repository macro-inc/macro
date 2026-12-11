//! External chat access extractor: an external chat's grants are its own `entity_access`
//! rows, with nothing inherited from a project.

use entity_access_core::receipts::InternalAccessTarget;
use std::marker::PhantomData;
use std::sync::Arc;

use axum::{
    RequestPartsExt,
    extract::{FromRef, FromRequestParts, Path},
    http::request::Parts,
};
use tracing::Level;
use {
    macro_authorization_core::models::MacroAuthorization,
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::AnyPrincipal,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::OptionalMacroAuthorizationExtractor,
};

#[cfg(test)]
mod test;

use super::{ExtractorError, bot::generate_bot_entity_access_receipt};
use entity_access_core::{
    models::{Entity, EntityAccessAuth, EntityAccessReceipt, EntityType, RequiredPermission},
    ports::EntityAccessService,
};

#[derive(Debug, serde::Deserialize)]
struct ExternalChatAccessParams {
    chat_id: String,
}

/// Validates that the caller satisfies the required permission for the
/// external chat named by a `chat_id` path parameter.
///
/// Type parameter `T` specifies the required permission marker.
/// Type parameter `Svc` is the entity access service implementation.
/// Type parameter `Auth` is the authorization service implementation.
#[derive(Debug)]
pub struct ExternalChatAccessLevelExtractor<T: RequiredPermission, Svc, Auth> {
    /// The entity access receipt for the external chat.
    pub entity_access_receipt: EntityAccessReceipt<T>,
    _marker: PhantomData<(T, Svc, Auth)>,
}

impl<T, S, Svc, Auth> FromRequestParts<S> for ExternalChatAccessLevelExtractor<T, Svc, Auth>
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
            super::account_manager::entity_scopes(EntityType::ExternalChat),
        )?;

        let Path(ExternalChatAccessParams { chat_id }) = parts
            .extract::<Path<ExternalChatAccessParams>>()
            .await
            .map_err(|_| ExtractorError::BadRequest("missing chat_id path parameter"))?;

        if let Some(MacroAuthorization::Bot(authentication)) = authorization.authorization.as_ref()
        {
            let entity_access_receipt = generate_bot_entity_access_receipt::<T>(
                service.as_ref(),
                authentication,
                &chat_id,
                EntityType::ExternalChat,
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
        let macro_user_id = authorization
            .authorization
            .as_ref()
            .and_then(MacroAuthorization::acting_user)
            .map(|user| user.macro_user_id.clone());

        // An internal service with no acting user is trusted: it is Macro's
        // own machinery, not a person whose grants we could look up.
        if macro_user_id.is_none() && is_internal_access {
            return Ok(Self {
                entity_access_receipt: EntityAccessReceipt::dangerously_from_authenticated_internal(
                    InternalAccessTarget::Item(Entity {
                        entity_id: chat_id,
                        entity_type: EntityType::ExternalChat,
                    }),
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
                &chat_id,
                EntityType::ExternalChat,
                None,
            )
            .await
            .map_err(ExtractorError::from)?;

        Ok(Self {
            entity_access_receipt: EntityAccessReceipt::try_new(
                EntityAccessAuth::Authenticated(macro_user_id),
                Entity {
                    entity_id: chat_id,
                    entity_type: EntityType::ExternalChat,
                },
                permission,
            )?,
            _marker: PhantomData,
        })
    }
}
