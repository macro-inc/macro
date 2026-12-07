use super::*;
use activity_core::{EntityType, ports::ActivityAudienceExpander};
use entity_access_core::{
    models::{
        AccessError, AccessLevel, BotAccessScope, BotId, CallChannelInfo, EntityAccessReceipt,
        EntityPermission, RequiredPermission, TeamRole, UserTeamInfo,
    },
    ports::EntityAccessService,
};
use macro_user_id::{
    lowercased::Lowercase,
    user_id::{MacroUserId, MacroUserIdStr},
};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

const VIEWER: &str = "macro|viewer@example.com";

/// CRM access that sees `visible` records, knows which old ids `merged` into
/// which records, and remembers the keys it was asked to check.
#[derive(Clone, Default)]
struct Access {
    visible: HashSet<(EntityType, String)>,
    merged: HashMap<Uuid, Uuid>,
    asked: Arc<Mutex<Vec<(EntityType, String)>>>,
}

impl EntityAccessService for Access {
    async fn visible_crm_entities(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        entities: &[(EntityType, String)],
    ) -> Result<HashSet<(EntityType, String)>, AccessError> {
        self.asked.lock().unwrap().extend(entities.iter().cloned());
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

impl Access {
    fn merged_among(&self, ids: &[Uuid]) -> HashMap<Uuid, Uuid> {
        ids.iter()
            .filter_map(|id| self.merged.get(id).map(|survivor| (*id, *survivor)))
            .collect()
    }
}

fn key(kind: EntityType, id: Uuid) -> (EntityType, String) {
    (kind, id.to_string())
}

#[tokio::test]
async fn a_change_on_a_record_merged_into_another_shows_while_the_record_it_names_does() {
    let (person, kept_person) = (Uuid::now_v7(), Uuid::now_v7());
    let (company, kept_company) = (Uuid::now_v7(), Uuid::now_v7());
    let (hidden_person, hidden_kept) = (Uuid::now_v7(), Uuid::now_v7());
    let access = Arc::new(Access {
        visible: [
            key(EntityType::CrmContact, kept_person),
            key(EntityType::CrmCompany, kept_company),
        ]
        .into(),
        merged: [
            (person, kept_person),
            (company, kept_company),
            (hidden_person, hidden_kept),
        ]
        .into(),
        ..Access::default()
    });
    let audience = EntityAccessActivityAudience::new(access.clone());
    let rows = [
        key(EntityType::CrmContact, person),
        key(EntityType::CrmCompany, company),
        key(EntityType::CrmContact, hidden_person),
        key(EntityType::CrmContact, kept_person),
    ];

    let visible = audience
        .visible_entities(&MacroUserIdStr::parse_from_str(VIEWER).unwrap(), &rows)
        .await
        .unwrap();

    assert_eq!(
        visible,
        [
            key(EntityType::CrmContact, person),
            key(EntityType::CrmCompany, company),
            key(EntityType::CrmContact, kept_person),
        ]
        .into(),
        "a change on a merged-away record shows only while the viewer can see the record it was merged into"
    );
    let asked: HashSet<_> = access.asked.lock().unwrap().iter().cloned().collect();
    assert_eq!(
        asked,
        [
            key(EntityType::CrmContact, kept_person),
            key(EntityType::CrmCompany, kept_company),
            key(EntityType::CrmContact, hidden_kept),
        ]
        .into(),
        "access is checked on the records the old ids name now, never on an old id"
    );
}
