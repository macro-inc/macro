use std::collections::HashMap;

use entity_access_core::models::{
    AccessError, AccessLevel, BotAccessScope, BotId, CallChannelInfo, EntityAccessReceipt,
    EntityPermission, EntityType, RequiredPermission, TeamRole, UserTeamInfo,
};
use entity_access_core::ports::EntityAccessService;
use macro_user_id::{
    lowercased::Lowercase,
    user_id::{MacroUserId, MacroUserIdStr},
};
use uuid::Uuid;

#[derive(Clone, Default)]
pub(super) struct TeamAccessService {
    pub(super) teams: HashMap<String, Uuid>,
    pub(super) fail_lookup: bool,
    pub(super) channel_users: Vec<MacroUserIdStr<'static>>,
    /// Call permissions by call id: `Some` grants that level, `None` refuses
    /// access. A call not listed fails its lookup.
    pub(super) call_levels: HashMap<String, Option<AccessLevel>>,
}

impl EntityAccessService for TeamAccessService {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        _bot_id: BotId,
        _scope: BotAccessScope,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn get_access_level(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn get_entity_permission(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        entity_type: EntityType,
        _user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        match (entity_type, self.call_levels.get(entity_id)) {
            (EntityType::Call, Some(Some(access_level))) => Ok(EntityPermission::AccessLevel {
                access_level: *access_level,
            }),
            (EntityType::Call, Some(None)) => Err(AccessError::Unauthorized),
            _ => Err(AccessError::internal(
                "entity access service not configured",
            )),
        }
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        Ok(self.channel_users.clone())
    }

    async fn get_call_channel(
        &self,
        _call_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _channel_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn get_user_team(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        if self.fail_lookup {
            return Err(AccessError::internal("team lookup unavailable"));
        }
        Ok(self
            .teams
            .get(user_id.as_ref())
            .map(|team_id| UserTeamInfo {
                team_id: *team_id,
                role: TeamRole::Member,
            }))
    }
}
