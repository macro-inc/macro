use super::*;
use crate::models::{AccessError, BotReceiptScope};
use bot_id::BotId;

#[derive(Debug)]
struct RejectPermission;

impl RequiredPermission for RejectPermission {
    fn is_satisfied_by(_: &EntityPermission) -> bool {
        false
    }
}

#[test]
fn internal_targets_preserve_permission_representation_and_generic_bypass() {
    let cases = [
        (
            InternalAccessTarget::Channel {
                channel_id: "channel-1".into(),
            },
            EntityType::Channel,
            EntityPermission::ChannelRole {
                role: ParticipantRole::Owner,
            },
        ),
        (
            InternalAccessTarget::Call {
                call_id: "call-1".into(),
            },
            EntityType::Call,
            EntityPermission::ChannelRole {
                role: ParticipantRole::Owner,
            },
        ),
        (
            InternalAccessTarget::Entity(Entity {
                entity_id: "channel-1".into(),
                entity_type: EntityType::Channel,
            }),
            EntityType::Channel,
            EntityPermission::AccessLevel {
                access_level: AccessLevel::Owner,
            },
        ),
        (
            InternalAccessTarget::Entity(Entity {
                entity_id: "foreign-1".into(),
                entity_type: EntityType::ForeignEntity,
            }),
            EntityType::ForeignEntity,
            EntityPermission::AccessLevel {
                access_level: AccessLevel::View,
            },
        ),
        (
            InternalAccessTarget::Item(Entity {
                entity_id: "foreign-1".into(),
                entity_type: EntityType::ForeignEntity,
            }),
            EntityType::ForeignEntity,
            EntityPermission::AccessLevel {
                access_level: AccessLevel::Owner,
            },
        ),
    ];
    for (target, entity_type, permission) in cases {
        let receipt =
            EntityAccessReceipt::<RejectPermission>::dangerously_from_authenticated_internal(
                target,
            );
        assert!(matches!(receipt.auth(), EntityAccessAuth::Internal));
        assert_eq!(receipt.entity().entity_type, entity_type);
        assert_eq!(
            receipt.entity().entity_id,
            match entity_type {
                EntityType::Channel => "channel-1",
                EntityType::Call => "call-1",
                EntityType::ForeignEntity => "foreign-1",
                _ => unreachable!(),
            }
        );
        assert_eq!(*receipt.entity_permission(), permission);
    }
}

#[test]
fn resolved_user_and_bot_permissions_still_enforce_the_requirement() {
    let user = MacroUserIdStr::try_from_email("user@example.com").unwrap();
    let permission = EntityPermission::AccessLevel {
        access_level: AccessLevel::Owner,
    };
    assert!(matches!(
        EntityAccessReceipt::<RejectPermission>::try_new_authenticated_user(
            user.clone(),
            Entity {
                entity_id: "document-1".into(),
                entity_type: EntityType::Document
            },
            permission,
        ),
        Err(AccessError::Unauthorized)
    ));
    let bot = BotId::new_from_uuid(uuid::Uuid::from_u128(1)).into_storage_id();
    assert!(matches!(
        EntityAccessReceipt::<RejectPermission>::try_new_bot(
            bot,
            BotReceiptScope::User { acting_user: user },
            Entity {
                entity_id: "document-1".into(),
                entity_type: EntityType::Document
            },
            permission,
        ),
        Err(AccessError::Unauthorized)
    ));
}

#[test]
fn recorded_ownership_preserves_the_owner_fast_path_without_granting_nonowners() {
    let user = MacroUserIdStr::try_from_email("owner@example.com").unwrap();
    let other = MacroUserIdStr::try_from_email("other@example.com").unwrap();
    let entity = Entity {
        entity_id: "document-1".into(),
        entity_type: EntityType::Document,
    };
    let receipt = EntityAccessReceipt::<RejectPermission>::for_recorded_owner(
        user.clone(),
        &Owner::User(user.clone()),
        entity.clone(),
    )
    .unwrap();
    assert_eq!(receipt.acting_user_id(), Some(&user));
    assert_eq!(
        *receipt.entity_permission(),
        EntityPermission::AccessLevel {
            access_level: AccessLevel::Owner
        }
    );
    assert!(
        EntityAccessReceipt::<RejectPermission>::for_recorded_owner(
            other,
            &Owner::User(user.clone()),
            entity.clone(),
        )
        .is_none()
    );
    assert!(
        EntityAccessReceipt::<RejectPermission>::for_recorded_owner(
            user,
            &Owner::Team(uuid::Uuid::from_u128(1)),
            entity,
        )
        .is_none()
    );
}

#[test]
fn owner_and_internal_fast_paths_do_not_evaluate_the_requirement() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static EVALUATIONS: AtomicUsize = AtomicUsize::new(0);
    #[derive(Debug)]
    struct CountAndReject;
    impl RequiredPermission for CountAndReject {
        fn is_satisfied_by(_: &EntityPermission) -> bool {
            EVALUATIONS.fetch_add(1, Ordering::SeqCst);
            false
        }
    }
    let user = MacroUserIdStr::try_from_email("owner@example.com").unwrap();
    let receipt = EntityAccessReceipt::<CountAndReject>::for_recorded_owner(
        user.clone(),
        &Owner::User(user),
        Entity {
            entity_id: "document-1".into(),
            entity_type: EntityType::Document,
        },
    );
    assert!(receipt.is_some());
    let receipt = EntityAccessReceipt::<CountAndReject>::dangerously_from_authenticated_internal(
        InternalAccessTarget::Channel {
            channel_id: "channel-1".into(),
        },
    );
    assert!(matches!(receipt.auth(), EntityAccessAuth::Internal));
    assert_eq!(EVALUATIONS.load(Ordering::SeqCst), 0);
}
