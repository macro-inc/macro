use super::*;
use agent_session_core::error::Result as SessionResult;
use agent_session_core::ports::{AcceptedControl, QueuedControl};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use shared_entity_registry::OwnedPurgeOutcome;
use {
    entity_access_core::models::AccessError, entity_access_core::models::AccessLevel,
    entity_access_core::models::BotAccessScope, entity_access_core::models::CallChannelInfo,
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::EntityPermission,
    entity_access_core::models::EntityType, entity_access_core::models::RequiredPermission,
    entity_access_core::models::TeamRole, entity_access_core::models::UserTeamInfo,
};
use {
    macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
    macro_authorization_inbound::INTERNAL_MACRO_USER_ID_HEADER,
};

#[derive(Default)]
struct Controls {
    deleted: Mutex<Vec<AgentSessionId>>,
    controls: Mutex<Vec<(AgentSessionId, Option<MacroUserIdStr<'static>>)>>,
}
impl AgentSessionNotificationRecipient for Controls {
    async fn purge_owned_session(
        &self,
        _: AgentSessionId,
        _: &Owner,
    ) -> SessionResult<OwnedPurgeOutcome> {
        unreachable!()
    }
    async fn delete_user_sessions(&self, _: MacroUserIdStr<'static>) -> SessionResult<()> {
        unreachable!()
    }
    async fn session_deleted(&self, id: AgentSessionId) -> SessionResult<()> {
        self.deleted.lock().unwrap().push(id);
        Ok(())
    }
    async fn control_event(
        &self,
        id: AgentSessionId,
        event: ControlEvent,
    ) -> SessionResult<AcceptedControl> {
        self.controls.lock().unwrap().push((id, event.actor));
        Ok(AcceptedControl {
            action_id: AgentActionId::mint(),
            disposition: agent_session_core::ports::ControlDisposition::Sent,
        })
    }
    async fn queued_controls(&self, _: AgentSessionId) -> SessionResult<Vec<QueuedControl>> {
        unreachable!()
    }
    async fn edit_queued_control(
        &self,
        _: AgentSessionId,
        _: AgentActionId,
        _: String,
        _: Option<MacroUserIdStr<'static>>,
        _: agent_session_core::model::PrompterKind,
    ) -> SessionResult<()> {
        unreachable!()
    }
    async fn remove_queued_control(
        &self,
        _: AgentSessionId,
        _: AgentActionId,
        _: Option<MacroUserIdStr<'static>>,
    ) -> SessionResult<()> {
        unreachable!()
    }
    async fn steer_queued_control(
        &self,
        _: AgentSessionId,
        _: AgentActionId,
        _: Option<MacroUserIdStr<'static>>,
    ) -> SessionResult<()> {
        unreachable!()
    }
    async fn set_sandbox_size(&self, _: AgentSessionId, _: SandboxSize) -> SessionResult<()> {
        unreachable!()
    }
    async fn session_harness(
        &self,
        _: AgentSessionId,
    ) -> SessionResult<Option<harness_id::HarnessId>> {
        unreachable!()
    }
}

#[derive(Clone)]
struct FakeEntityAccessService {
    access_level: Option<AccessLevel>,
}
impl EntityAccessService for FakeEntityAccessService {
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
        bot_id: BotId,
        scope: BotAccessScope,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        let _ = (bot_id, scope, entity_id, entity_type);
        unreachable!()
    }

    async fn get_access_level(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        assert_eq!(user_id.unwrap().as_ref(), OWNER);
        assert_eq!(entity_id, AgentSessionId::TEST_A.to_string());
        assert_eq!(entity_type, EntityType::AgentSession);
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

async fn request(
    controls: Arc<Controls>,
    level: AccessLevel,
    method: &str,
    suffix: &str,
    key: bool,
    user: bool,
    body: serde_json::Value,
) -> StatusCode {
    let auth = MacroAuthorizationServiceImpl::new(
        FakeJwtValidator,
        InternalAuthConfig {
            api_key: "test-key".into(),
            default_user_id: None,
        },
        SelfBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    let router = super::super::tool_actions::agent_session_tool_actions_router(
        AgentSessionControlState::new(
            controls,
            Arc::new(FakeEntityAccessService {
                access_level: Some(level),
            }),
            MacroAuthorizationState::new(Arc::new(auth)),
        ),
    );
    let mut req = Request::builder()
        .method(method)
        .uri(format!(
            "/internal/agent-sessions/{}{suffix}",
            AgentSessionId::TEST_A
        ))
        .header("content-type", "application/json");
    if key {
        req = req.header(INTERNAL_API_KEY_HEADER, "test-key");
    }
    if user {
        req = req.header(INTERNAL_MACRO_USER_ID_HEADER, OWNER);
    }
    router
        .oneshot(req.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap()
        .status()
}

#[tokio::test]
async fn only_internal_callers_learn_which_methods_the_actions_take() {
    let controls = Arc::new(Controls::default());
    for (suffix, method) in [("", "GET"), ("/control", "PUT")] {
        for (key, user, expected) in [
            (false, false, StatusCode::UNAUTHORIZED),
            (false, true, StatusCode::UNAUTHORIZED),
            (true, true, StatusCode::METHOD_NOT_ALLOWED),
        ] {
            assert_eq!(
                request(
                    controls.clone(),
                    AccessLevel::Owner,
                    method,
                    suffix,
                    key,
                    user,
                    serde_json::json!({}),
                )
                .await,
                expected,
                "{method} {suffix} key={key} user={user}"
            );
        }
    }
    assert!(controls.deleted.lock().unwrap().is_empty());
    assert!(controls.controls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn internal_actions_require_user_identity_and_sufficient_entity_access() {
    let controls = Arc::new(Controls::default());
    for (key, user) in [(false, false), (false, true), (true, false)] {
        assert_eq!(
            request(
                controls.clone(),
                AccessLevel::Owner,
                "DELETE",
                "",
                key,
                user,
                serde_json::Value::Null
            )
            .await,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        request(
            controls.clone(),
            AccessLevel::Edit,
            "DELETE",
            "",
            true,
            true,
            serde_json::Value::Null
        )
        .await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            controls.clone(),
            AccessLevel::View,
            "POST",
            "/control",
            true,
            true,
            serde_json::json!({"type":"stop"})
        )
        .await,
        StatusCode::UNAUTHORIZED
    );
    assert!(controls.deleted.lock().unwrap().is_empty());
    assert!(controls.controls.lock().unwrap().is_empty());
    assert_eq!(
        request(
            controls.clone(),
            AccessLevel::Owner,
            "DELETE",
            "",
            true,
            true,
            serde_json::Value::Null
        )
        .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(*controls.deleted.lock().unwrap(), [AgentSessionId::TEST_A]);
    assert_eq!(
        request(
            controls.clone(),
            AccessLevel::Edit,
            "POST",
            "/control",
            true,
            true,
            serde_json::json!({"type":"prompt","prompt":"Continue"})
        )
        .await,
        StatusCode::OK
    );
    assert_eq!(
        *controls.controls.lock().unwrap(),
        [(
            AgentSessionId::TEST_A,
            Some(MacroUserIdStr::try_from(OWNER.to_owned()).unwrap())
        )]
    );
}

#[tokio::test]
async fn tools_cannot_approve_requests_or_supply_another_actor() {
    let controls = Arc::new(Controls::default());
    for body in [
        serde_json::json!({"type":"respondToPermission"}),
        serde_json::json!({"type":"respondElicitation"}),
        serde_json::json!({"type":"prompt","prompt":"Hello","actor":STRANGER}),
    ] {
        assert_eq!(
            request(
                controls.clone(),
                AccessLevel::Owner,
                "POST",
                "/control",
                true,
                true,
                body
            )
            .await,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert!(controls.controls.lock().unwrap().is_empty());
}

#[derive(Clone)]
struct ActivityReads(Arc<std::sync::atomic::AtomicUsize>);
impl ::activity_core::ports::AgentActivityReads for ActivityReads {
    type Err = std::io::Error;
    async fn agent_activity(
        &self,
        session: Uuid,
        _: Option<Uuid>,
        _: Option<(chrono::DateTime<Utc>, Uuid)>,
        _: std::num::NonZeroU32,
    ) -> Result<::activity_core::ActivityFeedPage, Self::Err> {
        assert_eq!(session, AgentSessionId::TEST_A.as_uuid());
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(::activity_core::ActivityFeedPage {
            records: Vec::new(),
            next: None,
        })
    }
}

#[tokio::test]
async fn session_activity_requires_view_access_and_valid_pagination_before_reading() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let reads = Arc::new(AtomicUsize::new(0));
    for (level, query, expected) in [
        (None, "", StatusCode::UNAUTHORIZED),
        (Some(AccessLevel::View), "", StatusCode::OK),
        (
            Some(AccessLevel::View),
            "?limit=101",
            StatusCode::BAD_REQUEST,
        ),
        (
            Some(AccessLevel::View),
            "?beforeId=00000000-0000-0000-0000-000000000001",
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let auth = MacroAuthorizationServiceImpl::new(
            FakeJwtValidator,
            InternalAuthConfig {
                api_key: "test-key".into(),
                default_user_id: None,
            },
            SelfBotAuthorizer,
            NoUserApiKeyAuthorizer,
        );
        // Nested exactly as the service mounts it, so the served path is tested.
        let router = axum::Router::new().nest(
            "/agent-sessions",
            super::super::activity::router(super::super::activity::AgentActivityState::new(
                ActivityReads(reads.clone()),
                Arc::new(FakeEntityAccessService {
                    access_level: level,
                }),
                MacroAuthorizationState::new(Arc::new(auth)),
                Arc::new(::activity_core::property_visibility::NoActivityPropertyVisibility),
            )),
        );
        let request = Request::builder()
            .uri(format!(
                "/agent-sessions/{}/activity{query}",
                AgentSessionId::TEST_A
            ))
            .header(INTERNAL_API_KEY_HEADER, "test-key")
            .header(INTERNAL_MACRO_USER_ID_HEADER, OWNER)
            .body(Body::empty())
            .unwrap();
        assert_eq!(router.oneshot(request).await.unwrap().status(), expected);
    }
    assert_eq!(reads.load(Ordering::SeqCst), 1);
}

mod property_history {
    use activity_core::ports::ActivityFeedPage;
    use activity_core::ports::AgentActivityReads;
    use activity_core::property_visibility::{
        ActivityPropertyVisibility, PropertyVisibilityFuture,
    };
    use activity_core::{
        Action, ActivityRecord, Actor, EntityType, PropertyChange, RecordedAction,
    };
    use agent_session_core::activity::{AgentActivityCursor, read};
    use chrono::{DateTime, Utc};
    use entity_access_core::models::{EntityAccessReceipt, ViewAccessLevel};
    use macro_user_id::user_id::MacroUserIdStr;
    use model_owner::Owner;
    use std::num::NonZeroU32;
    use uuid::Uuid;

    const OWNER: &str = "macro|owner@example.com";
    const TEAMMATE: &str = "macro|teammate@example.com";

    struct History;
    impl AgentActivityReads for History {
        type Err = std::io::Error;
        async fn agent_activity(
            &self,
            _: Uuid,
            _: Option<Uuid>,
            cursor: Option<(DateTime<Utc>, Uuid)>,
            _: NonZeroU32,
        ) -> Result<ActivityFeedPage, Self::Err> {
            Ok(ActivityFeedPage {
                records: [101, 102]
                    .map(|property| ActivityRecord {
                        id: Uuid::from_u128(property),
                        actor: Actor::new_from_user(MacroUserIdStr::parse_from_str(OWNER).unwrap()),
                        subject_id: OWNER.into(),
                        entity_type: EntityType::Document,
                        entity_id: Uuid::from_u128(1).to_string(),
                        action: RecordedAction::Known(Action::PropertyChanged(PropertyChange {
                            property: Uuid::from_u128(property).to_string(),
                            from: Some(serde_json::json!("previous value")),
                            to: Some(serde_json::json!("current value")),
                        })),
                        occurred_at: Utc::now(),
                        agent_correlation_id: None,
                        agent_verb: None,
                    })
                    .into(),
                next: cursor,
            })
        }
    }

    struct Definitions;
    impl ActivityPropertyVisibility for Definitions {
        fn visible_properties<'a>(
            &'a self,
            viewer: Option<&'a Owner>,
            ids: &'a [Uuid],
        ) -> PropertyVisibilityFuture<'a> {
            Box::pin(async move {
                let owner = matches!(viewer, Some(Owner::User(user)) if user.as_ref() == OWNER);
                Ok(ids
                    .iter()
                    .copied()
                    .filter(|id| owner || *id == Uuid::from_u128(102))
                    .collect())
            })
        }
    }

    #[tokio::test]
    async fn session_view_access_does_not_grant_private_property_history() {
        for (viewer, expected) in [(OWNER, 2), (TEAMMATE, 1)] {
            let receipt =
                EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_authenticated_user(
                    MacroUserIdStr::parse_from_str(viewer).unwrap(),
                    &Uuid::from_u128(5).to_string(),
                    EntityType::AgentSession,
                );
            let cursor = AgentActivityCursor {
                occurred_at: Utc::now(),
                id: Uuid::from_u128(9),
            };
            let page = read(
                &History,
                &entity_access_core::ports::NoOpEntityAccessService,
                &Definitions,
                &receipt,
                None,
                Some(cursor.clone()),
                NonZeroU32::new(100).unwrap(),
            )
            .await
            .unwrap();
            assert_eq!(page.activities.len(), expected);
            assert_eq!(page.next_cursor.unwrap().id, cursor.id);
            let values = serde_json::to_value(&page.activities).unwrap();
            assert!(
                values.to_string().contains("current value"),
                "readable values must be retained"
            );
            if viewer == TEAMMATE {
                assert_eq!(page.activities[0].id, Uuid::from_u128(102));
            }
        }
    }
}
