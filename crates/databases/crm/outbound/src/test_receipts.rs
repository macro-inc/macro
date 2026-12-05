//! Test-only bindings for existing internal capabilities across the core boundary.

use crm_core::auth::{CrmCompanyReceipt, CrmContactReceipt, CrmTeamReceipt};
use macro_user_id::{
    lowercased::Lowercase,
    user_id::{MacroUserId, MacroUserIdStr},
};
use uuid::Uuid;
use {
    entity_access_core::models::AccessError, entity_access_core::models::AccessLevel,
    entity_access_core::models::BotAccessScope, entity_access_core::models::BotId,
    entity_access_core::models::CallChannelInfo, entity_access_core::models::EntityAccessReceipt,
    entity_access_core::models::EntityPermission, entity_access_core::models::EntityType,
    entity_access_core::models::RequiredPermission, entity_access_core::models::TeamRole,
    entity_access_core::models::UserTeamInfo, entity_access_core::ports::EntityAccessService,
};

#[derive(Clone)]
struct ReceiptBindingFacts {
    entity_id: Uuid,
    entity_type: EntityType,
    team_id: Uuid,
    team_role: TeamRole,
}

impl EntityAccessService for ReceiptBindingFacts {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        panic!("unexpected generate_entity_access_receipt call")
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        _bot_id: BotId,
        _scope: BotAccessScope,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        panic!("unexpected generate_bot_entity_access_receipt call")
    }

    async fn get_access_level(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        panic!("unexpected get_access_level call")
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        panic!("unexpected check_access call")
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        panic!("unexpected check_public_access call")
    }

    async fn get_entity_permission(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _organization_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        panic!("unexpected get_entity_permission call")
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        assert!(user_id.is_none());
        assert_eq!(entity_id, self.entity_id.to_string());
        assert_eq!(entity_type, self.entity_type);
        Ok((
            EntityPermission::AccessLevel {
                access_level: AccessLevel::Owner,
            },
            self.team_id,
            self.team_role,
        ))
    }

    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        panic!("unexpected get_users_by_entity call")
    }

    async fn get_call_channel(
        &self,
        _call_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        panic!("unexpected get_call_channel call")
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _channel_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        panic!("unexpected get_call_channel_by_channel_id call")
    }

    async fn get_user_team(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        panic!("unexpected get_user_team call")
    }
}

pub(crate) async fn company<T: RequiredPermission>(id: Uuid, team: Uuid) -> CrmCompanyReceipt<T> {
    company_with_role(id, team, TeamRole::Owner).await
}

pub(crate) async fn company_with_role<T: RequiredPermission>(
    id: Uuid,
    team: Uuid,
    role: TeamRole,
) -> CrmCompanyReceipt<T> {
    let facts = ReceiptBindingFacts {
        entity_id: id,
        entity_type: EntityType::CrmCompany,
        team_id: team,
        team_role: role,
    };
    let receipt = EntityAccessReceipt::dangerously_assert_internal_user(
        &id.to_string(),
        EntityType::CrmCompany,
    );
    CrmCompanyReceipt::from_internal_receipt(&facts, receipt)
        .await
        .expect("internal CRM binding")
}

pub(crate) async fn contact<T: RequiredPermission>(id: Uuid, team: Uuid) -> CrmContactReceipt<T> {
    contact_with_role(id, team, TeamRole::Owner).await
}

pub(crate) async fn contact_with_role<T: RequiredPermission>(
    id: Uuid,
    team: Uuid,
    role: TeamRole,
) -> CrmContactReceipt<T> {
    let facts = ReceiptBindingFacts {
        entity_id: id,
        entity_type: EntityType::CrmContact,
        team_id: team,
        team_role: role,
    };
    let receipt = EntityAccessReceipt::dangerously_assert_internal_user(
        &id.to_string(),
        EntityType::CrmContact,
    );
    CrmContactReceipt::from_internal_receipt(&facts, receipt)
        .await
        .expect("internal CRM binding")
}

pub(crate) fn team<T: RequiredPermission>(id: Uuid) -> CrmTeamReceipt<T> {
    CrmTeamReceipt::from_team_receipt(EntityAccessReceipt::dangerously_assert_internal_user(
        &id.to_string(),
        EntityType::Team,
    ))
    .expect("internal team capability")
}
