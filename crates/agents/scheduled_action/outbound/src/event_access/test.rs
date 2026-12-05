use super::*;
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use macro_uuid::{Uuid, generate_uuid_v7};
use serde_json::json;
use std::sync::{Arc, Mutex};
use {
    entity_access_core::models::AccessLevel, entity_access_core::models::BotAccessScope,
    entity_access_core::models::BotId, entity_access_core::models::CallChannelInfo,
    entity_access_core::models::Entity, entity_access_core::models::EntityAccessReceipt,
    entity_access_core::models::EntityPermission, entity_access_core::models::RequiredPermission,
    entity_access_core::models::TeamRole, entity_access_core::models::UserTeamInfo,
};

#[derive(Clone)]
struct AccessService {
    permission: EntityPermission,
    calls: Arc<Mutex<Vec<(String, String, EntityType)>>>,
}
impl EntityAccessService for AccessService {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        _: Option<i64>,
        _: &str,
        _: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        unreachable!("event routines never accept link-only access")
    }
    async fn generate_relationship_access_receipt<T: RequiredPermission>(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        id: &Uuid,
        kind: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        self.calls
            .lock()
            .unwrap()
            .push((user.as_ref().to_string(), id.to_string(), kind));
        EntityAccessReceipt::try_new_authenticated_user(
            MacroUserIdStr::try_from(user.as_ref().to_string()).unwrap(),
            Entity {
                entity_id: id.to_string(),
                entity_type: kind,
            },
            self.permission,
        )
    }
    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        _: BotId,
        _: BotAccessScope,
        _: &str,
        _: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        unreachable!()
    }
    async fn get_access_level(
        &self,
        _: Option<&MacroUserId<Lowercase<'_>>>,
        _: &str,
        _: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        unreachable!()
    }
    async fn check_access(
        &self,
        _: Option<&MacroUserId<Lowercase<'_>>>,
        _: &str,
        _: EntityType,
        _: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        unreachable!()
    }
    async fn check_public_access(
        &self,
        _: &str,
        _: EntityType,
        _: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        unreachable!()
    }
    async fn get_entity_permission(
        &self,
        _: Option<&MacroUserId<Lowercase<'_>>>,
        _: &str,
        _: EntityType,
        _: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        unreachable!()
    }
    async fn get_crm_entity_permission_with_team(
        &self,
        _: Option<&MacroUserId<Lowercase<'_>>>,
        _: &str,
        _: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        unreachable!()
    }
    async fn get_users_by_entity(
        &self,
        _: &str,
        _: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        unreachable!()
    }
    async fn get_call_channel(&self, _: &Uuid) -> Result<Option<CallChannelInfo>, AccessError> {
        unreachable!()
    }
    async fn get_call_channel_by_channel_id(
        &self,
        _: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        unreachable!()
    }
    async fn get_user_team(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        unreachable!()
    }
}

#[tokio::test]
async fn mints_entity_specific_receipts_for_exact_owner_and_entity() {
    let owner = MacroUserIdStr::parse_from_str("macro|owner@macro.com").unwrap();
    for (name, kind, permission) in [
        (
            "email.message_received",
            EntityType::EmailThread,
            EntityPermission::AccessLevel {
                access_level: AccessLevel::View,
            },
        ),
        (
            "document.deleted",
            EntityType::Document,
            EntityPermission::AccessLevel {
                access_level: AccessLevel::View,
            },
        ),
        (
            "document.updated",
            EntityType::Document,
            EntityPermission::AccessLevel {
                access_level: AccessLevel::View,
            },
        ),
        (
            "call.started",
            EntityType::Call,
            EntityPermission::AccessLevel {
                access_level: AccessLevel::View,
            },
        ),
        (
            "call.ended",
            EntityType::Call,
            EntityPermission::AccessLevel {
                access_level: AccessLevel::View,
            },
        ),
        (
            "channel.created",
            EntityType::Channel,
            EntityPermission::ChannelViewOnly,
        ),
        (
            "channel.created",
            EntityType::Channel,
            EntityPermission::ChannelRole {
                role: entity_access_core::models::ParticipantRole::Member,
            },
        ),
    ] {
        let service = AccessService {
            permission,
            calls: Arc::default(),
        };
        let adapter = EventAccessAdapter::new(service.clone(), Claims(false));
        let event: EventReference = serde_json::from_value(json!({"event_id":generate_uuid_v7(), "event_name":name, "entity_id":generate_uuid_v7(), "message_id": if name == "email.message_received" {Some(generate_uuid_v7())} else {None}})).unwrap();
        let receipt = adapter.authorize(&owner, &event).await.unwrap().unwrap();
        assert!(receipt.authorizes(&owner, &event));
        assert_eq!(
            *service.calls.lock().unwrap(),
            vec![(
                owner.to_string(),
                event.entity_id().unwrap().to_string(),
                kind
            )]
        );
    }
}

#[tokio::test]
async fn wrong_permission_family_is_denied_not_reinterpreted() {
    let owner = MacroUserIdStr::parse_from_str("macro|owner@macro.com").unwrap();
    for (name, permission) in [
        ("document.updated", EntityPermission::ChannelViewOnly),
        ("call.started", EntityPermission::ChannelViewOnly),
        ("call.ended", EntityPermission::ChannelViewOnly),
        (
            "channel.created",
            EntityPermission::AccessLevel {
                access_level: AccessLevel::Owner,
            },
        ),
    ] {
        let adapter = EventAccessAdapter::new(
            AccessService {
                permission,
                calls: Arc::default(),
            },
            Claims(false),
        );
        let event = serde_json::from_value(json!({"event_id":generate_uuid_v7(), "event_name":name, "entity_id":generate_uuid_v7(), "message_id":null})).unwrap();
        assert!(adapter.authorize(&owner, &event).await.unwrap().is_none());
    }
}

#[test]
fn denial_and_missing_entities_are_distinct_from_infrastructure_failures() {
    for error in [
        AccessError::Unauthorized,
        AccessError::UnauthorizedWithMessage("denied"),
        AccessError::NotFound("missing"),
    ] {
        assert!(access_result::<()>(Err(error)).unwrap().is_none());
    }
    for error in [
        AccessError::Unavailable(rootcause::report!("offline")),
        AccessError::internal("broken"),
        AccessError::BadRequest("invalid"),
    ] {
        assert!(access_result::<()>(Err(error)).is_err());
    }
}

/// Whether every user has a claim to every installation.
struct Claims(bool);
impl GithubInstallationClaims for Claims {
    async fn is_linked(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<bool, github_core::models::GithubError> {
        Ok(self.0)
    }

    async fn has_claim(
        &self,
        _: &MacroUserIdStr<'_>,
        _: u64,
    ) -> Result<bool, github_core::models::GithubError> {
        Ok(self.0)
    }
}

fn github_event(installation_id: u64) -> EventReference {
    serde_json::from_value(json!({
        "event_id": generate_uuid_v7(),
        "event_name": "github",
        "github": { "event": "push", "installation_id": installation_id },
    }))
    .unwrap()
}

#[tokio::test]
async fn github_deliveries_follow_the_installation_claim_and_bind_to_it() {
    let owner = MacroUserIdStr::parse_from_str("macro|owner@macro.com").unwrap();
    let service = AccessService {
        permission: EntityPermission::AccessLevel {
            access_level: AccessLevel::View,
        },
        calls: Arc::default(),
    };
    let event = github_event(7);

    let claimed = EventAccessAdapter::new(service.clone(), Claims(true));
    let capability = claimed.authorize(&owner, &event).await.unwrap().unwrap();
    assert!(capability.authorizes(&owner, &event));
    assert!(!capability.authorizes(&owner, &github_event(8)));
    let stranger = MacroUserIdStr::parse_from_str("macro|stranger@macro.com").unwrap();
    assert!(!capability.authorizes(&stranger, &event));

    let unclaimed = EventAccessAdapter::new(service.clone(), Claims(false));
    assert!(unclaimed.authorize(&owner, &event).await.unwrap().is_none());
    assert!(service.calls.lock().unwrap().is_empty());
}
