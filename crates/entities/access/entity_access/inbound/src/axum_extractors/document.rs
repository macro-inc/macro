//! Document access extractor.

#[cfg(test)]
mod test;

use entity_access_core::receipts::InternalAccessTarget;
use std::marker::PhantomData;
use std::sync::Arc;

use axum::{
    Extension, RequestPartsExt,
    extract::{FromRef, FromRequestParts},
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

use super::{ExtractorError, RequiredPermission, bot::generate_bot_entity_access_receipt};
use entity_access_core::{
    models::{
        AccessLevel, Entity, EntityAccessAuth, EntityAccessReceipt, EntityPermission, EntityType,
        ViewAccessLevel,
    },
    ports::EntityAccessService,
};
use entity_basic_types::DocumentBasic;

/// Validates that the user has at least the required access level to a document.
///
/// Type parameter `T` specifies the required access level (ViewAccessLevel, EditAccessLevel, etc.)
/// Type parameter `Svc` is the entity access service implementation.
/// Type parameter `Auth` is the authorization service implementation.
///
/// # Prerequisites
///
/// - Document context must be loaded (`DocumentBasic` in extensions)
#[derive(Debug)]
pub struct DocumentAccessExtractor<T: RequiredPermission, Svc, Auth> {
    /// The entity access receipt
    pub entity_access_receipt: EntityAccessReceipt<T>,
    _marker: PhantomData<(T, Svc, Auth)>,
}

impl<T, S, Svc, Auth> FromRequestParts<S> for DocumentAccessExtractor<T, Svc, Auth>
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

        let document_context: Extension<DocumentBasic> = parts
            .extract()
            .await
            .inspect_err(|error| tracing::error!(error=?error, "document context missing"))
            .map_err(|_| ExtractorError::Internal)?;

        super::account_manager::refuse_out_of_scope(
            authorization.authorization.as_ref(),
            super::account_manager::document_scopes(document_context.sub_type),
        )?;

        if let Some(MacroAuthorization::Bot(authentication)) = &authorization.authorization {
            let entity_access_receipt = generate_bot_entity_access_receipt::<T>(
                service.as_ref(),
                authentication,
                &document_context.document_id,
                EntityType::Document,
            )
            .await?;

            if document_context.deleted_at.is_some()
                && !matches!(
                    entity_access_receipt.entity_permission(),
                    EntityPermission::AccessLevel {
                        access_level: AccessLevel::Owner
                    }
                )
            {
                return Err(ExtractorError::UnauthorizedWithMessage(
                    "only owner can access deleted resource",
                ));
            }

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

        if macro_user_id.is_none() && is_internal_access {
            return Ok(Self {
                entity_access_receipt: EntityAccessReceipt::dangerously_from_authenticated_internal(
                    InternalAccessTarget::Item(Entity {
                        entity_id: document_context.document_id.clone(),
                        entity_type: EntityType::Document,
                    }),
                ),
                _marker: PhantomData,
            });
        }

        // Check ownership only if authenticated
        if let Some(ref user_id) = macro_user_id
            && let Some(entity_access_receipt) = EntityAccessReceipt::for_recorded_owner(
                user_id.clone(),
                &document_context.owner,
                Entity {
                    entity_id: document_context.document_id.clone(),
                    entity_type: EntityType::Document,
                },
            )
        {
            return Ok(Self {
                entity_access_receipt,
                _marker: PhantomData,
            });
        }

        let access_level = match service
            .get_access_level(
                macro_user_id.as_deref(),
                &document_context.document_id,
                EntityType::Document,
            )
            .await
            .map_err(ExtractorError::from)?
        {
            Some(access_level) => access_level,
            None => return Err(ExtractorError::Unauthorized),
        };

        // Deleted items are only accessible by owner. Checked after access so
        // a caller with none can't tell a deleted document from a private one.
        if document_context.deleted_at.is_some() {
            return Err(ExtractorError::UnauthorizedWithMessage(
                "only owner can access deleted resource",
            ));
        }

        let permission = EntityPermission::AccessLevel { access_level };
        Ok(Self {
            entity_access_receipt: EntityAccessReceipt::try_new(
                macro_user_id
                    .map(EntityAccessAuth::Authenticated)
                    .unwrap_or(EntityAccessAuth::Unauthenticated),
                Entity {
                    entity_id: document_context.document_id.clone(),
                    entity_type: EntityType::Document,
                },
                permission,
            )?,
            _marker: PhantomData,
        })
    }
}

/// How to answer a request for a document id that has no document.
#[derive(Debug)]
pub enum MissingDocument {
    /// An internal service called: say the document doesn't exist.
    RevealToInternal,
    /// Anyone else gets the rejection [`DocumentAccessExtractor`] gives a
    /// caller with no access to a document that exists, so a missing id and a
    /// private one answer alike.
    Reject(ExtractorError),
}

/// Authenticates the request and decides how to answer it for `document_id`,
/// which has no document. Run it where a route finds the document missing,
/// in place of a "not found" answer, so a caller without credentials (or
/// without access) can't learn which ids exist.
///
/// It reads the credential and asks the access service exactly as
/// [`DocumentAccessExtractor`] does, so a rejected credential, a bot, a
/// signed-in user and an anonymous caller each get the answer, and spend
/// about the time, that a document they can't open would cost them.
#[tracing::instrument(skip(state, parts))]
pub async fn missing_document<S, Svc, Auth>(
    parts: &mut Parts,
    state: &S,
    document_id: &str,
) -> MissingDocument
where
    Arc<Svc>: FromRef<S>,
    Svc: EntityAccessService,
    MacroAuthorizationState<Auth>: FromRef<S>,
    Auth: MacroAuthorizationService,
    S: Send + Sync + 'static,
{
    let service = <Arc<Svc>>::from_ref(state);

    let authorization =
        match OptionalMacroAuthorizationExtractor::<Auth, AnyPrincipal>::from_request_parts(
            parts, state,
        )
        .await
        {
            Ok(authorization) => authorization.authorization,
            Err(rejection) => return MissingDocument::Reject(rejection.into()),
        };

    // Held to the scope of a plain document, the commonest kind, so an
    // account manager can't tell a missing id from one.
    if let Err(refusal) = super::account_manager::refuse_out_of_scope(
        authorization.as_ref(),
        super::account_manager::document_scopes(None),
    ) {
        return MissingDocument::Reject(refusal);
    }

    if let Some(MacroAuthorization::Bot(authentication)) = &authorization {
        let rejection = generate_bot_entity_access_receipt::<ViewAccessLevel>(
            service.as_ref(),
            authentication,
            document_id,
            EntityType::Document,
        )
        .await
        .err()
        .unwrap_or(ExtractorError::Unauthorized);
        return MissingDocument::Reject(rejection);
    }

    if authorization
        .as_ref()
        .is_some_and(MacroAuthorization::is_internal)
    {
        return MissingDocument::RevealToInternal;
    }

    let macro_user_id = authorization
        .as_ref()
        .and_then(MacroAuthorization::acting_user)
        .map(|user| user.macro_user_id.clone());

    // Grants can outlive a purged document; with no document there is no
    // access either way, but the lookup keeps the answer and its timing the
    // same as for a private document.
    let rejection = match service
        .get_access_level(macro_user_id.as_deref(), document_id, EntityType::Document)
        .await
    {
        Ok(_) => ExtractorError::Unauthorized,
        Err(error) => ExtractorError::from(error),
    };
    MissingDocument::Reject(rejection)
}
