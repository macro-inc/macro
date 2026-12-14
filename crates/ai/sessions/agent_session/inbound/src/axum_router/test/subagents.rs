use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::axum_router::subagents::{
    SubagentFeatureGate, SubagentRunsRouterState, router as subagents_router,
};
use agent_session_core::subagent_runs::{
    DelegateCommand, SubagentMode, SubagentRun, SubagentRunError, SubagentRunSnapshot,
    SubagentRunStatus, SubagentRunSummary, SubagentRunTranscript, SubagentRuns,
};
use entity_access_core::models::{
    AccessError, AccessLevel, BotAccessScope, CallChannelInfo, EntityAccessReceipt,
    EntityPermission, EntityType, RequiredPermission, TeamRole, UserTeamInfo,
};
use entity_access_core::ports::EntityAccessService;
use macro_user_id::{
    lowercased::Lowercase,
    user_id::{MacroUserId, MacroUserIdStr},
};

#[derive(Clone, Copy)]
struct OwnerGrant;

impl EntityAccessService for OwnerGrant {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        _: Option<i64>,
        _: &str,
        _: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        Err(AccessError::internal("not used"))
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        _: BotId,
        _: BotAccessScope,
        _: &str,
        _: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        Err(AccessError::internal("not used"))
    }

    async fn get_access_level(
        &self,
        _: Option<&MacroUserId<Lowercase<'_>>>,
        _: &str,
        _: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        Ok(Some(AccessLevel::Owner))
    }

    async fn check_access(
        &self,
        _: Option<&MacroUserId<Lowercase<'_>>>,
        _: &str,
        _: EntityType,
        _: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Ok(AccessLevel::Owner)
    }

    async fn check_public_access(
        &self,
        _: &str,
        _: EntityType,
        _: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn get_entity_permission(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _: &str,
        _: EntityType,
        _: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        if user_id.is_some_and(|id| id.as_ref() == OWNER) {
            Ok(EntityPermission::AccessLevel {
                access_level: AccessLevel::Owner,
            })
        } else {
            Err(AccessError::Unauthorized)
        }
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _: Option<&MacroUserId<Lowercase<'_>>>,
        _: &str,
        _: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        Err(AccessError::internal("not used"))
    }

    async fn get_users_by_entity(
        &self,
        _: &str,
        _: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        Err(AccessError::internal("not used"))
    }

    async fn get_call_channel(&self, _: &Uuid) -> Result<Option<CallChannelInfo>, AccessError> {
        Err(AccessError::internal("not used"))
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        Err(AccessError::internal("not used"))
    }

    async fn get_user_team(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        Ok(None)
    }
}

#[derive(Default)]
struct RecordingSubagentRuns {
    list_calls: AtomicUsize,
    stop_calls: AtomicUsize,
}

impl SubagentRuns for RecordingSubagentRuns {
    fn delegate(
        &self,
        _: DelegateCommand,
    ) -> Pin<Box<dyn Future<Output = Result<SubagentRun, SubagentRunError>> + Send + '_>> {
        Box::pin(async { Err(SubagentRunError::UnknownRun) })
    }

    fn list<'a>(
        &'a self,
        _: &'a MacroUserIdStr<'static>,
        _: AgentSessionId,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<SubagentRunSnapshot>, SubagentRunError>> + Send + 'a>>
    {
        self.list_calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(async {
            Ok(vec![SubagentRunSnapshot {
                run_id: Uuid::nil(),
                title: "Active run".to_owned(),
                mode: SubagentMode::Active,
                status: SubagentRunStatus::Running,
                model: "google/gemini-3.8-flash".to_owned(),
                tier: None,
                reasoning_effort: None,
                started_at: Utc::now(),
                finished_at: None,
                tool_count: 1,
                current_tool: Some("Inspecting files".to_owned()),
                recent_steps: vec!["Inspecting files".to_owned()],
                pending_approvals: Vec::new(),
                artifacts: Vec::new(),
                result_preview: None,
                pending_approvals: Vec::new(),
            }])
        })
    }

    fn stop<'a>(
        &'a self,
        _: &'a MacroUserIdStr<'static>,
        _: AgentSessionId,
        run_id: Uuid,
        _: bool,
    ) -> Pin<Box<dyn Future<Output = Result<SubagentRun, SubagentRunError>> + Send + 'a>> {
        self.stop_calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move {
            Ok(SubagentRun {
                run_id,
                title: "Active run".to_owned(),
                mode: SubagentMode::Active,
                status: SubagentRunStatus::Cancelled,
                model: "google/gemini-3.8-flash".to_owned(),
                tier: None,
                reasoning_effort: None,
                result: String::new(),
            })
        })
    }

    fn message<'a>(
        &'a self,
        _: &'a MacroUserIdStr<'static>,
        _: AgentSessionId,
        _: Uuid,
        _: String,
    ) -> Pin<Box<dyn Future<Output = Result<SubagentRun, SubagentRunError>> + Send + 'a>> {
        Box::pin(async { Err(SubagentRunError::UnknownRun) })
    }

    fn search<'a>(
        &'a self,
        _: &'a MacroUserIdStr<'static>,
        _: AgentSessionId,
        _: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<SubagentRunSummary>, SubagentRunError>> + Send + 'a>>
    {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn read<'a>(
        &'a self,
        _: &'a MacroUserIdStr<'static>,
        _: AgentSessionId,
        _: Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<SubagentRunTranscript, SubagentRunError>> + Send + 'a>>
    {
        Box::pin(async { Err(SubagentRunError::UnknownRun) })
    }
}

struct StaticGate(bool);

impl SubagentFeatureGate for StaticGate {
    fn is_enabled<'a>(
        &'a self,
        _: &'a MacroUserIdStr<'_>,
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        let enabled = self.0;
        Box::pin(async move { enabled })
    }
}

fn build_router(runs: Arc<RecordingSubagentRuns>, gate: Option<bool>) -> Router {
    let auth = MacroAuthorizationServiceImpl::new(
        FakeJwtValidator,
        InternalAuthConfig {
            api_key: "test-internal-key".into(),
            default_user_id: None,
        },
        SelfBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    let mut state = SubagentRunsRouterState::new(
        runs,
        Arc::new(OwnerGrant),
        MacroAuthorizationState::new(Arc::new(auth)),
    );
    if let Some(enabled) = gate {
        state = state.with_feature_gate(Arc::new(StaticGate(enabled)));
    }
    subagents_router(state)
}

#[tokio::test]
async fn subagent_http_routes_short_circuit_with_zero_service_calls_when_flag_off() {
    let session_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();

    // Both default (unconfigured) gate and explicit Flag-OFF gate fail closed.
    for gate in [None, Some(false)] {
        let runs = Arc::new(RecordingSubagentRuns::default());
        let app = build_router(Arc::clone(&runs), gate);

        let list_response = app
            .clone()
            .oneshot(
                Request::get(format!("/{session_id}/subagents"))
                    .header(header::AUTHORIZATION, format!("Bearer {OWNER}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(list_response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(list_response.into_body(), 8192)
            .await
            .unwrap();
        let payload: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(payload, serde_json::json!({ "runs": [] }));
        assert_eq!(
            runs.list_calls.load(Ordering::SeqCst),
            0,
            "Flag-OFF GET /subagents must execute zero backend queries"
        );

        let stop_response = app
            .oneshot(
                Request::post(format!("/{session_id}/subagents/{run_id}/stop"))
                    .header(header::AUTHORIZATION, format!("Bearer {OWNER}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(stop_response.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            runs.stop_calls.load(Ordering::SeqCst),
            0,
            "Flag-OFF POST /subagents/{{run_id}}/stop must execute zero backend calls"
        );
    }

    // Flag-ON gate forwards both routes cleanly.
    let runs = Arc::new(RecordingSubagentRuns::default());
    let app = build_router(Arc::clone(&runs), Some(true));
    let list_response = app
        .clone()
        .oneshot(
            Request::get(format!("/{session_id}/subagents"))
                .header(header::AUTHORIZATION, format!("Bearer {OWNER}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(list_response.into_body(), 8192)
        .await
        .unwrap();
    let payload: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(payload["runs"].as_array().unwrap().len(), 1);
    assert_eq!(runs.list_calls.load(Ordering::SeqCst), 1);

    let stop_response = app
        .oneshot(
            Request::post(format!("/{session_id}/subagents/{run_id}/stop"))
                .header(header::AUTHORIZATION, format!("Bearer {OWNER}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(stop_response.status(), StatusCode::OK);
    assert_eq!(runs.stop_calls.load(Ordering::SeqCst), 1);
}
