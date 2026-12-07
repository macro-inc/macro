use std::collections::HashMap;

use super::*;
use crate::code_check::test::Checker;
use crate::code_upgrade::NoCodeUpgrades;
use crate::ports::{DraftHandBacks, RequestSessions};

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

#[tokio::test]
async fn a_check_says_what_saving_would_refuse_and_saves_nothing() {
    let repo = Arc::new(FakeRepo::default());
    let (tx, mut rx) = tokio::sync::mpsc::channel(32);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let svc = ScheduledActionServiceImpl::new(
        Arc::clone(&repo),
        Arc::new(FakeExecutor::default()),
        tx,
        grants(&repo),
    )
    .with_code(Arc::new(Checker::default()), Arc::new(NoCodeUpgrades));
    let config = program_configuration(
        // Event triggers are off on this host.
        json!({"type": "events", "filters": [{"events": ["email.message_received"]}]}),
        json!([
            { "type": "agent", "model": "m", "instructions": "Research it" },
            { "type": "code", "title": "Label it", "source": "bad" },
        ]),
    );

    let check = svc
        .check_action(&user_principal(), config, Vec::new(), Vec::new(), None)
        .await
        .unwrap();

    assert!(!check.ok);
    assert_eq!(
        check.problems,
        [ActionPolicyError::EventManagementDisabled.to_string()]
    );
    let [failing] = check.steps.as_slice() else {
        panic!("{:?}", check.steps);
    };
    // Its place among all the steps.
    assert_eq!(failing.index, 1);
    assert_eq!(failing.title, "Label it");
    assert!(repo.actions.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_clean_check_returns_the_routine_as_saving_would_store_it() {
    let svc = checking_service(
        Arc::new(PanickingHandBacks),
        Arc::new(Invocations::default()),
    );
    let config = program_configuration(
        json!({ "type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC" }),
        steps(&["good"]),
    );

    let check = svc
        .check_action(&user_principal(), config, Vec::new(), Vec::new(), None)
        .await
        .unwrap();

    assert!(check.ok, "{check:?}");
    assert!(check.problems.is_empty() && check.steps.is_empty());
    assert_eq!(check.routine.task["steps"][0]["id"], "make_a_task");
    assert!(check.routine.task["sdk"].is_string());
}

/// A check outside any draft never reaches the store.
struct PanickingHandBacks;

#[async_trait::async_trait]
impl DraftHandBacks for PanickingHandBacks {
    async fn begin(&self, _: Uuid, _: &MacroUserIdStr<'static>, _: bot_id::BotId) -> Result<()> {
        unreachable!()
    }
    async fn record(
        &self,
        _: Uuid,
        _: &MacroUserIdStr<'static>,
        _: &crate::models::RoutineCheck,
        _: &[crate::models::CreatedItem],
    ) -> Result<bool> {
        unreachable!("a check without an invocation is no draft's")
    }
    async fn handed_back(&self, _: Uuid) -> Result<crate::ports::HandedBack> {
        unreachable!()
    }
    async fn finish(&self, _: Uuid) -> Result<()> {
        unreachable!()
    }
    async fn stale(&self, _: DateTime<Utc>, _: u16) -> Result<Vec<crate::ports::StaleDraft>> {
        unreachable!()
    }
}

fn app(slug: &str, name: &str) -> AgentMcpServer {
    AgentMcpServer {
        app_slug: slug.into(),
        server_name: name.into(),
    }
}

#[tokio::test]
async fn a_check_keeps_at_most_ten_missing_apps() {
    let svc = checking_service(
        Arc::new(PanickingHandBacks),
        Arc::new(Invocations::default()),
    );
    let config = program_configuration(
        json!({ "type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC" }),
        steps(&["good"]),
    );
    let named = (0..12)
        .map(|n| app(&format!("app_{n}"), &format!("App {n}")))
        .collect();

    let check = svc
        .check_action(&user_principal(), config, Vec::new(), named, None)
        .await
        .unwrap();

    assert_eq!(check.missing_apps.len(), 10);
    assert_eq!(check.missing_apps[9].app_slug, "app_9");
}
