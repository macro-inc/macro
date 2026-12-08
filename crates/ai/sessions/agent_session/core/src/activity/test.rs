use super::*;
use activity_core::{
    Action, ActivityFeedPage, ActivityRecord, Actor, EntityType, RecordedAction,
    ports::AgentActivityReads, property_visibility::NoActivityPropertyVisibility,
};
use entity_access_core::{
    models::{
        AccessError, AccessLevel, BotAccessScope, BotId, BotReceiptScope, CallChannelInfo, Entity,
        EntityAccessReceipt, EntityPermission, RequiredPermission, TeamRole, UserTeamInfo,
    },
    ports::EntityAccessService,
};
use macro_user_id::{
    lowercased::Lowercase,
    user_id::{MacroUserId, MacroUserIdStr},
};
use std::collections::{HashMap, HashSet};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

const VIEWER: &str = "macro|viewer@example.com";

/// A session's activity: one change per entity id, in order.
struct Reads(Vec<(EntityType, String)>);

impl AgentActivityReads for Reads {
    type Err = std::io::Error;
    async fn agent_activity(
        &self,
        _: Uuid,
        _: Option<Uuid>,
        _: Option<(DateTime<Utc>, Uuid)>,
        _: NonZeroU32,
    ) -> Result<ActivityFeedPage, Self::Err> {
        Ok(ActivityFeedPage {
            records: self
                .0
                .iter()
                .map(|(kind, id)| ActivityRecord {
                    id: Uuid::now_v7(),
                    actor: Actor::new_from_user(MacroUserIdStr::parse_from_str(VIEWER).unwrap()),
                    subject_id: VIEWER.to_owned(),
                    entity_type: *kind,
                    entity_id: id.clone(),
                    action: RecordedAction::Known(Action::Edited),
                    occurred_at: Utc::now(),
                    agent_correlation_id: None,
                    agent_verb: None,
                })
                .collect(),
            next: None,
        })
    }
}

/// CRM access that sees `visible` records, knows which old ids were `merged`
/// into which records, and counts its merged-id `lookups`.
#[derive(Clone, Default)]
struct Access {
    visible: HashSet<(EntityType, String)>,
    merged: HashMap<Uuid, Uuid>,
    lookups: Arc<AtomicUsize>,
}

impl Access {
    fn merged_among(&self, ids: &[Uuid]) -> HashMap<Uuid, Uuid> {
        self.lookups.fetch_add(1, Ordering::SeqCst);
        ids.iter()
            .filter_map(|id| self.merged.get(id).map(|survivor| (*id, *survivor)))
            .collect()
    }
}

impl EntityAccessService for Access {
    async fn visible_crm_entities(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        entities: &[(EntityType, String)],
    ) -> Result<HashSet<(EntityType, String)>, AccessError> {
        Ok(entities
            .iter()
            .filter(|key| self.visible.contains(key))
            .cloned()
            .collect())
    }
    async fn merged_crm_company_ids(
        &self,
        company_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, AccessError> {
        Ok(self.merged_among(company_ids))
    }
    async fn merged_crm_contact_ids(
        &self,
        contact_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, AccessError> {
        Ok(self.merged_among(contact_ids))
    }
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        _: Option<i64>,
        _: &str,
        _: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        unreachable!()
    }
    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        bot: BotId,
        scope: BotAccessScope,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        let BotAccessScope::Team { team_id } = scope else {
            unreachable!()
        };
        if !self.visible.contains(&(entity_type, entity_id.to_owned())) {
            return Err(AccessError::Unauthorized);
        }
        EntityAccessReceipt::try_new_bot(
            bot.into_storage_id(),
            BotReceiptScope::Team { team_id },
            Entity {
                entity_id: entity_id.to_owned(),
                entity_type,
            },
            EntityPermission::AccessLevel {
                access_level: AccessLevel::View,
            },
        )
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

fn session() -> Entity {
    Entity {
        entity_id: Uuid::now_v7().to_string(),
        entity_type: EntityType::AgentSession,
    }
}

fn view() -> EntityPermission {
    EntityPermission::AccessLevel {
        access_level: AccessLevel::View,
    }
}

#[tokio::test]
async fn a_change_the_session_made_on_a_person_since_merged_stays_on_its_card() {
    let (person, kept_person) = (Uuid::now_v7(), Uuid::now_v7());
    let (hidden_person, hidden_kept) = (Uuid::now_v7(), Uuid::now_v7());
    let document = Uuid::now_v7().to_string();
    let contact = |id: Uuid| (EntityType::CrmContact, id.to_string());
    let reads = Reads(vec![
        contact(person),
        contact(hidden_person),
        contact(kept_person),
        (EntityType::Document, document.clone()),
    ]);
    let access = Access {
        visible: [contact(kept_person)].into(),
        merged: [(person, kept_person), (hidden_person, hidden_kept)].into(),
        ..Access::default()
    };
    let shown = [person.to_string(), kept_person.to_string(), document];
    let limit = NonZeroU32::new(50).unwrap();

    let as_viewer = EntityAccessReceipt::try_new_authenticated_user(
        MacroUserIdStr::parse_from_str(VIEWER).unwrap(),
        session(),
        view(),
    )
    .unwrap();
    let as_team_bot = EntityAccessReceipt::try_new_bot(
        BotId::TEST_A.into_storage_id(),
        BotReceiptScope::Team {
            team_id: Uuid::now_v7(),
        },
        session(),
        view(),
    )
    .unwrap();
    for (who, receipt) in [("a viewer", as_viewer), ("a team bot", as_team_bot)] {
        access.lookups.store(0, Ordering::SeqCst);
        let page = read(
            &reads,
            &access,
            &NoActivityPropertyVisibility,
            &receipt,
            None,
            None,
            limit,
        )
        .await
        .unwrap();
        let ids: Vec<_> = page
            .activities
            .iter()
            .map(|row| row.entity_id.clone())
            .collect();
        assert_eq!(ids, shown, "as {who}");
        assert_eq!(
            access.lookups.load(Ordering::SeqCst),
            1,
            "as {who}, the page's old ids resolve in one lookup"
        );
    }

    access.lookups.store(0, Ordering::SeqCst);
    let internal = EntityAccessReceipt::dangerously_assert_internal_user(
        &session().entity_id,
        session().entity_type,
    );
    let page = read(
        &reads,
        &access,
        &NoActivityPropertyVisibility,
        &internal,
        None,
        None,
        limit,
    )
    .await
    .unwrap();
    assert_eq!(page.activities.len(), 4, "an internal read keeps every row");
    assert_eq!(
        access.lookups.load(Ordering::SeqCst),
        0,
        "an internal read checks no record, so it resolves no old id"
    );
}
