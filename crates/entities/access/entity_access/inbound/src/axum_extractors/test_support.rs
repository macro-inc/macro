use std::sync::{Arc, Mutex};

use axum::extract::FromRef;
use macro_user_id::{
    cowlike::CowLike,
    lowercased::Lowercase,
    user_id::{MacroUserId, MacroUserIdStr},
};
use model_user::UserContext;
use rootcause::Report;
use uuid::Uuid;
use {
    macro_authorization_core::models::BotActingUserClaims,
    macro_authorization_core::models::BotAuthentication,
    macro_authorization_core::models::BotScope,
    macro_authorization_core::models::InternalIdentityClaims,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::models::MacroUserAuthentication,
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};

use super::RequiredPermission;
use entity_access_core::{
    models::{
        AccessError, AccessLevel, BotAccessScope, BotId, CallChannelInfo, Entity,
        EntityAccessReceipt, EntityPermission, EntityType, TeamRole, UserTeamInfo,
    },
    ports::EntityAccessService,
};

pub(super) const INTERNAL_KEY: &str = "valid-internal-key";
pub(super) const USER_ID: &str = "macro|user@example.com";
pub(super) const BOT_ACTING_USER_ID: &str = "macro|bot-acting-user@example.com";
pub(super) const BOT_ACTING_USER_ORGANIZATION_ID: i32 = 42;
pub(super) const BOT_ID: BotId = BotId::new_from_uuid(Uuid::from_u128(1));
pub(super) const BOT_TEAM_ID: Uuid = Uuid::from_u128(3);
pub(super) const VALID_BOT_TOKEN: &str = "valid-bot-token";
pub(super) const MALFORMED_SYSTEM_BOT_TOKEN: &str = "malformed-system-bot-token";

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct AccessCall {
    pub(super) user_id: Option<String>,
    pub(super) entity_id: String,
    pub(super) entity_type: EntityType,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct BotAccessCall {
    pub(super) bot_id: BotId,
    pub(super) scope: BotAccessScope,
    pub(super) entity_id: String,
    pub(super) entity_type: EntityType,
}

#[derive(Clone, Debug)]
pub(super) struct FakeEntityAccessService {
    access_level: Option<AccessLevel>,
    bot_permission: Option<EntityPermission>,
    calls: Arc<Mutex<Vec<AccessCall>>>,
    bot_calls: Arc<Mutex<Vec<BotAccessCall>>>,
}

impl FakeEntityAccessService {
    pub(super) fn new(access_level: Option<AccessLevel>) -> Self {
        Self {
            access_level,
            bot_permission: access_level
                .map(|access_level| EntityPermission::AccessLevel { access_level }),
            calls: Arc::new(Mutex::new(Vec::new())),
            bot_calls: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub(super) fn with_bot_permission(mut self, permission: EntityPermission) -> Self {
        self.bot_permission = Some(permission);
        self
    }

    pub(super) fn calls(&self) -> Vec<AccessCall> {
        self.calls.lock().expect("calls lock poisoned").clone()
    }

    pub(super) fn bot_calls(&self) -> Vec<BotAccessCall> {
        self.bot_calls
            .lock()
            .expect("bot calls lock poisoned")
            .clone()
    }
}

impl EntityAccessService for FakeEntityAccessService {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        let access_level = self.access_level.ok_or(AccessError::Unauthorized)?;
        EntityAccessReceipt::try_new_authenticated_user(
            MacroUserIdStr(user_id.clone().into_owned()),
            Entity {
                entity_id: entity_id.into(),
                entity_type,
            },
            EntityPermission::AccessLevel { access_level },
        )
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        bot_id: BotId,
        scope: BotAccessScope,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        self.bot_calls
            .lock()
            .expect("bot calls lock poisoned")
            .push(BotAccessCall {
                bot_id,
                scope: scope.clone(),
                entity_id: entity_id.to_string(),
                entity_type,
            });

        if matches!(
            entity_type,
            EntityType::User | EntityType::ChannelMessage | EntityType::StaticFile
        ) {
            return Err(AccessError::BadRequest("Unsupported bot entity type"));
        }

        let permission = self.bot_permission.ok_or(AccessError::Unauthorized)?;
        EntityAccessReceipt::try_new_bot(
            bot_id.into_storage_id(),
            (&scope).into(),
            Entity {
                entity_id: entity_id.to_string(),
                entity_type,
            },
            permission,
        )
    }

    async fn get_access_level(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        self.calls
            .lock()
            .expect("calls lock poisoned")
            .push(AccessCall {
                user_id: user_id.map(|user_id| user_id.as_ref().to_string()),
                entity_id: entity_id.to_string(),
                entity_type,
            });

        Ok(self.access_level)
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
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        entity_type: EntityType,
        _user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        let access_level = self
            .get_access_level(user_id, entity_id, entity_type)
            .await?
            .ok_or(AccessError::Unauthorized)?;
        Ok(EntityPermission::AccessLevel { access_level })
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        panic!("unexpected get_crm_entity_permission_with_team call")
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

#[derive(Clone, Debug, Default)]
pub(super) struct FakeAuthorizationService;

impl MacroAuthorizationService for FakeAuthorizationService {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        match jwt {
            "valid" => Ok(user_context(USER_ID)),
            "expired" => Err(Report::new(MacroAuthorizationError::CredentialsExpired)),
            _ => Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        }
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        Report<MacroAuthorizationError>,
    > {
        self.authorize(jwt)
            .await
            .map(macro_authorization_core::models::ValidatedCredential::session)
    }

    async fn authorize_bot(
        &self,
        token: &str,
        bot_scope: BotScope,
        _claims: Option<BotActingUserClaims>,
    ) -> Result<BotAuthentication, Report<MacroAuthorizationError>> {
        match token {
            VALID_BOT_TOKEN => Ok(valid_bot_authentication(bot_scope)),
            MALFORMED_SYSTEM_BOT_TOKEN => Ok(malformed_system_bot_authentication(bot_scope)),
            _ => Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        }
    }

    async fn authorize_internal(
        &self,
        provided_key: &str,
        claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        if provided_key != INTERNAL_KEY {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }

        Ok(claims.user_id.as_deref().map(user_context))
    }
}

pub(super) fn valid_bot_authentication(bot_scope: BotScope) -> BotAuthentication {
    match bot_scope {
        BotScope::User => user_scoped_bot_authentication(),
        BotScope::Team => team_scoped_bot_authentication(),
    }
}

pub(super) fn user_scoped_bot_authentication() -> BotAuthentication {
    BotAuthentication {
        bot_id: BOT_ID,
        token_id: Uuid::from_u128(2),
        bot_scope: BotScope::User,
        team_id: None,
        acting_user: Some(MacroUserAuthentication {
            origin: macro_authorization_core::models::CredentialOrigin::Bot,
            agent_id: None,
            agent_via: None,
            routine_id: None,
            artifact_id: None,
            macro_user_id: MacroUserIdStr::try_from(BOT_ACTING_USER_ID.to_string())
                .expect("valid bot acting user id"),
            user_context: user_context_with_organization(
                BOT_ACTING_USER_ID,
                Some(BOT_ACTING_USER_ORGANIZATION_ID),
            ),
        }),
    }
}

pub(super) fn team_scoped_bot_authentication() -> BotAuthentication {
    BotAuthentication {
        bot_id: BOT_ID,
        token_id: Uuid::from_u128(2),
        bot_scope: BotScope::Team,
        team_id: Some(BOT_TEAM_ID),
        acting_user: None,
    }
}

pub(super) fn malformed_system_bot_authentication(bot_scope: BotScope) -> BotAuthentication {
    BotAuthentication {
        bot_id: BOT_ID,
        token_id: Uuid::from_u128(2),
        bot_scope,
        team_id: None,
        acting_user: None,
    }
}

fn user_context(user_id: &str) -> UserContext {
    user_context_with_organization(user_id, None)
}

fn user_context_with_organization(user_id: &str, organization_id: Option<i32>) -> UserContext {
    UserContext {
        user_id: user_id.to_string(),
        fusion_user_id: "fusion-user-id".to_string(),
        organization_id,
        permissions: None,
    }
}

#[derive(Clone)]
pub(super) struct TestState {
    pub(super) entity_access: Arc<FakeEntityAccessService>,
    authorization: MacroAuthorizationState<FakeAuthorizationService>,
}

impl TestState {
    pub(super) fn new(access_level: Option<AccessLevel>) -> Self {
        Self {
            entity_access: Arc::new(FakeEntityAccessService::new(access_level)),
            authorization: MacroAuthorizationState::new(Arc::new(FakeAuthorizationService)),
        }
    }
}

impl FromRef<TestState> for Arc<FakeEntityAccessService> {
    fn from_ref(state: &TestState) -> Self {
        state.entity_access.clone()
    }
}

impl FromRef<TestState> for MacroAuthorizationState<FakeAuthorizationService> {
    fn from_ref(state: &TestState) -> Self {
        state.authorization.clone()
    }
}
