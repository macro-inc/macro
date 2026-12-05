//! Pure receipt policy for facts established by transport authentication.

use crate::models::{
    AccessLevel, Entity, EntityAccessAuth, EntityAccessReceipt, EntityPermission, EntityType,
    ParticipantRole, RequiredPermission,
};
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use std::marker::PhantomData;

#[cfg(test)]
mod test;

/// The resource shape used by an authenticated internal-service extractor.
///
/// The generic entity-permission endpoint reports access levels; the channel
/// and call extractors report channel roles, including for internal services.
pub enum InternalAccessTarget {
    /// A channel-role receipt for a channel.
    Channel {
        /// The channel identifier from the request.
        channel_id: String,
    },
    /// A channel-role receipt for a call.
    Call {
        /// The call identifier resolved by the extractor.
        call_id: String,
    },
    /// An owner access-level receipt from an item extractor, including history.
    Item(Entity),
    /// A generic entity-permission receipt; foreign entities receive view.
    Entity(Entity),
}

impl<T: RequiredPermission> EntityAccessReceipt<T> {
    /// Mint the fixed permission for an already authenticated internal service.
    ///
    /// The caller must first verify internal credentials with no acting user.
    /// This preserves the extractor policy: internal services bypass `T`,
    /// channel/call extractors report owner roles, item extractors report owner
    /// access, and generic entity access
    /// reports owner access except for foreign entities, which report view.
    /// This does not accept a caller-selected permission.
    pub fn dangerously_from_authenticated_internal(target: InternalAccessTarget) -> Self {
        let (entity, entity_permission) = match target {
            InternalAccessTarget::Channel { channel_id } => (
                Entity {
                    entity_id: channel_id,
                    entity_type: EntityType::Channel,
                },
                EntityPermission::ChannelRole {
                    role: ParticipantRole::Owner,
                },
            ),
            InternalAccessTarget::Call { call_id } => (
                Entity {
                    entity_id: call_id,
                    entity_type: EntityType::Call,
                },
                EntityPermission::ChannelRole {
                    role: ParticipantRole::Owner,
                },
            ),
            InternalAccessTarget::Item(entity) => (
                entity,
                EntityPermission::AccessLevel {
                    access_level: AccessLevel::Owner,
                },
            ),
            InternalAccessTarget::Entity(entity) => {
                let access_level = match entity.entity_type {
                    EntityType::ForeignEntity => AccessLevel::View,
                    _ => AccessLevel::Owner,
                };
                (entity, EntityPermission::AccessLevel { access_level })
            }
        };

        Self {
            auth: EntityAccessAuth::Internal,
            entity,
            entity_permission,
            _marker: PhantomData,
        }
    }

    /// Mint an owner receipt only when the recorded owner matches the user.
    ///
    /// The user must already be authenticated. As in the entity extractors,
    /// recorded ownership grants owner access without applying `T`; the
    /// caller keeps this check before refusing access to deleted resources.
    pub fn for_recorded_owner(
        user_id: MacroUserIdStr<'static>,
        owner: &Owner,
        entity: Entity,
    ) -> Option<Self> {
        if !owner.is_user(&user_id) {
            return None;
        }
        Some(Self {
            auth: EntityAccessAuth::Authenticated(user_id),
            entity,
            entity_permission: EntityPermission::AccessLevel {
                access_level: AccessLevel::Owner,
            },
            _marker: PhantomData,
        })
    }
}
