//! The service's routine check against the Postgres draft store: a draft's
//! session hands its check back through the rows, across replicas.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use agent_session_core::model::AgentSessionId;
use anyhow::Result;
use bots_core::models::AgentMcpServer;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::{Uuid, generate_uuid_v7};
use model_owner::CreationPrincipal;
use serde_json::json;
use sqlx::PgPool;
use {
    agent_session_core::routines::PrepareRoutineSession,
    agent_session_core::routines::PreparedRoutineSession,
    agent_session_core::routines::PromptRoutineSession,
    agent_session_core::routines::RoutineActionStatus,
    agent_session_core::routines::RoutinePromptAccepted,
    agent_session_core::routines::RoutineSessionAction,
    agent_session_core::routines::RoutineSessionError,
    agent_session_core::routines::RoutineSessions,
    agent_session_core::routines::ValidateRoutineSession,
    agent_session_core::routines::ValidatedRoutineSession,
};

use super::PgDraftHandBacks;
use scheduled_action_core::code_check::test::Checker;
use scheduled_action_core::code_upgrade::NoCodeUpgrades;
use scheduled_action_core::drafts::{Draft, DraftAgent, DraftContext, DraftRequest, RoutineDrafts};
use scheduled_action_core::event_runs::test_support::Rollout;
use scheduled_action_core::models::{ActionConfiguration, CreatedItem};
use scheduled_action_core::ports::{
    DraftHandBacks, RequestSessions, RoutineDraftService, ScheduledActionService,
};
use scheduled_action_core::service::ScheduledActionServiceImpl;
use scheduled_action_core::service::test::{
    FakeExecutor, FakeRepo, grants, program_configuration, user, user_principal,
};

/// A replica's scheduler: its own service over its own adapters.
fn checking_service(
    hand_backs: Arc<dyn DraftHandBacks>,
    sessions: Arc<dyn RequestSessions>,
) -> impl ScheduledActionService {
    let repo = Arc::new(FakeRepo::default());
    let (tx, mut rx) = tokio::sync::mpsc::channel(32);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    ScheduledActionServiceImpl::new(
        Arc::clone(&repo),
        Arc::new(FakeExecutor::default()),
        tx,
        grants(&repo),
    )
    .with_event_routines(Rollout(Some(true)))
    .with_code(Arc::new(Checker::default()), Arc::new(NoCodeUpgrades))
    .with_draft_hand_backs(hand_backs, sessions)
}

/// Code-mode invocations by session, as their credentials name them.
#[derive(Default)]
struct Invocations(Mutex<HashMap<Uuid, Uuid>>);

#[async_trait::async_trait]
impl RequestSessions for Invocations {
    async fn session_of(&self, correlation: Uuid) -> Result<Option<Uuid>> {
        Ok(self.0.lock().unwrap().get(&correlation).copied())
    }
}

fn steps(sources: &[&str]) -> serde_json::Value {
    json!(
        sources
            .iter()
            .map(|source| json!({ "type": "code", "title": "Make a task", "source": source }))
            .collect::<Vec<_>>()
    )
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_a_draft_sessions_own_check_is_kept_as_its_answer(pool: PgPool) {
    let hand_backs = Arc::new(PgDraftHandBacks::new(pool));
    let invocations = Arc::new(Invocations::default());
    let svc = checking_service(hand_backs.clone(), invocations.clone());
    let (session, correlation) = (generate_uuid_v7(), generate_uuid_v7());
    hand_backs
        .begin(session, &user(), bot_id::MACRO_NEW_BOT_ID)
        .await
        .unwrap();
    invocations.0.lock().unwrap().insert(correlation, session);
    let config = program_configuration(
        json!({ "type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC" }),
        steps(&["good"]),
    );

    // Someone else's program can't answer this draft...
    let stranger = CreationPrincipal::User(
        MacroUserIdStr::try_from("macro|stranger@macro.com".to_owned()).unwrap(),
    );
    svc.check_action(
        &stranger,
        config.clone(),
        Vec::new(),
        Vec::new(),
        Some(correlation),
    )
    .await
    .unwrap();
    // ...nor can a check that isn't from a session.
    svc.check_action(
        &user_principal(),
        config.clone(),
        Vec::new(),
        Vec::new(),
        None,
    )
    .await
    .unwrap();
    assert_eq!(hand_backs.handed_back(session).await.unwrap().checks, 0);

    svc.check_action(
        &user_principal(),
        config,
        Vec::new(),
        Vec::new(),
        Some(correlation),
    )
    .await
    .unwrap();
    let handed_back = hand_backs.handed_back(session).await.unwrap();
    assert_eq!(handed_back.checks, 1);
    assert!(handed_back.check.unwrap().ok);
}

/// A draft's session, whose turn checks its routine on another replica.
struct SessionOnAnotherReplica<Check> {
    replica: Check,
    invocations: Arc<Invocations>,
    deleted: Mutex<Vec<AgentSessionId>>,
}

impl<Check: ScheduledActionService> RoutineSessions for SessionOnAnotherReplica<Check> {
    async fn validate(
        &self,
        _: ValidateRoutineSession,
    ) -> Result<ValidatedRoutineSession, RoutineSessionError> {
        unreachable!()
    }

    async fn prepare(
        &self,
        command: PrepareRoutineSession,
    ) -> Result<PreparedRoutineSession, RoutineSessionError> {
        Ok(PreparedRoutineSession {
            session_id: command.session_id,
        })
    }

    async fn prompt(
        &self,
        command: PromptRoutineSession,
    ) -> Result<RoutinePromptAccepted, RoutineSessionError> {
        // The program's credential names an invocation of this session.
        let correlation = generate_uuid_v7();
        self.invocations
            .0
            .lock()
            .unwrap()
            .insert(correlation, command.action.session_id.as_uuid());
        let config = program_configuration(
            json!({ "type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC" }),
            steps(&["good"]),
        );
        self.replica
            .check_action(
                &CreationPrincipal::User(command.action.owner.clone()),
                ActionConfiguration {
                    automated_runs: None,
                    armed_by: None,
                    name: "Bug tasks".into(),
                    ..config
                },
                vec![CreatedItem {
                    entity_type: entity_kind::EntityType::Database,
                    entity_id: "bug-log".into(),
                }],
                Vec::new(),
                Some(correlation),
            )
            .await
            .unwrap();
        Ok(RoutinePromptAccepted {
            action_id: command.action.action_id,
            queued: false,
        })
    }

    async fn status(
        &self,
        _: RoutineSessionAction,
    ) -> Result<RoutineActionStatus, RoutineSessionError> {
        Ok(RoutineActionStatus::Succeeded)
    }

    async fn cancel(&self, _: RoutineSessionAction) -> Result<(), RoutineSessionError> {
        Ok(())
    }

    async fn delete(&self, command: RoutineSessionAction) -> Result<(), RoutineSessionError> {
        self.deleted.lock().unwrap().push(command.session_id);
        Ok(())
    }
}

/// The drafter and the session's check run in different processes: each
/// replica has its own service and its own store over one database, and
/// nothing in memory passes between them.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_check_made_on_one_replica_answers_a_draft_waiting_on_another(pool: PgPool) {
    let invocations = Arc::new(Invocations::default());
    // Replica B serves the check route the session's program calls.
    let replica_b = checking_service(
        Arc::new(PgDraftHandBacks::new(pool.clone())),
        invocations.clone(),
    );
    // Replica A serves the draft request and waits.
    let sessions = Arc::new(SessionOnAnotherReplica {
        replica: replica_b,
        invocations,
        deleted: Mutex::new(Vec::new()),
    });
    let replica_a = RoutineDrafts::new(
        Arc::new(Checker::default()),
        Arc::clone(&sessions),
        Arc::new(PgDraftHandBacks::new(pool.clone())) as Arc<dyn DraftHandBacks>,
        DraftAgent {
            bot: bot_id::MACRO_NEW_BOT_ID,
            guide: "",
        },
    );

    let draft = replica_a
        .draft(
            user(),
            DraftRequest::Routine {
                description: "every morning make a task".into(),
            },
            DraftContext {
                timezone: "UTC".into(),
                agent_model: "anthropic/claude-sonnet-5-5".into(),
                code: true,
                conditions: false,
                ignored_workspace: serde::de::IgnoredAny,
            },
        )
        .await
        .unwrap();

    let Draft::Routine(routine) = draft else {
        panic!("{draft:?}");
    };
    assert_eq!(routine.name, "Bug tasks");
    assert_eq!(routine.steps[0]["id"], "make_a_task");
    assert_eq!(
        routine.created.len(),
        1,
        "what the session made crosses too"
    );
    assert_eq!(sessions.deleted.lock().unwrap().len(), 1);
    let left = sqlx::query_scalar!(r#"SELECT COUNT(*) AS "count!" FROM scheduled_action_draft"#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0, "the draft's row is gone");
}

fn app(slug: &str, name: &str) -> AgentMcpServer {
    AgentMcpServer {
        app_slug: slug.into(),
        server_name: name.into(),
    }
}

/// A draft's session names the apps its routine needs that its owner hasn't
/// connected. The check keeps each one once, as an app, never one the
/// routine already requires, and the draft's row keeps them with the check.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_drafts_check_keeps_the_apps_it_needs_that_arent_connected(pool: PgPool) {
    let hand_backs = Arc::new(PgDraftHandBacks::new(pool));
    let invocations = Arc::new(Invocations::default());
    let svc = checking_service(hand_backs.clone(), invocations.clone());
    let (session, correlation) = (generate_uuid_v7(), generate_uuid_v7());
    hand_backs
        .begin(session, &user(), bot_id::MACRO_NEW_BOT_ID)
        .await
        .unwrap();
    invocations.0.lock().unwrap().insert(correlation, session);
    let mut config = program_configuration(
        json!({ "type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC" }),
        json!([{ "type": "agent", "model": "m", "instructions": "File the bugs." }]),
    );
    config.task["mcp_servers"] = json!([{ "app_slug": "linear", "server_name": "Linear" }]);

    let check = svc
        .check_action(
            &user_principal(),
            config,
            Vec::new(),
            vec![
                app(" github ", " GitHub "),
                app("github", "GitHub again"),
                // Required already.
                app("linear", "Linear"),
                app("not a slug", "Spaces"),
                app("notion", ""),
                app(&"a".repeat(101), "Long"),
                app("notion", "Notion"),
            ],
            Some(correlation),
        )
        .await
        .unwrap();

    let kept = [app("github", "GitHub"), app("notion", "Notion")];
    assert_eq!(check.missing_apps, kept);
    let handed_back = hand_backs.handed_back(session).await.unwrap();
    assert_eq!(handed_back.check.unwrap().missing_apps, kept);
}
