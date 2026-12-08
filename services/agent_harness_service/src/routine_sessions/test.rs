use {connectors_outbound::fake::FakeConnection, connectors_outbound::fake::FakeConnectors};

use super::*;

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").expect("a valid user id")
}

fn app(slug: &str) -> AgentMcpServer {
    AgentMcpServer {
        app_slug: slug.to_owned(),
        server_name: format!("{slug} name"),
    }
}

fn apps(
    fake: &FakeConnectors,
) -> RoutineConnectedApps<connectors_outbound::composition::Connectors> {
    RoutineConnectedApps::new(Arc::new(fake.build()))
}

fn held(slug: &str) -> FakeConnection {
    FakeConnection::app(slug).named(&format!("{slug} name"))
}

async fn sorted_slugs(
    apps: &RoutineConnectedApps<connectors_outbound::composition::Connectors>,
) -> Vec<String> {
    let mut slugs = apps.connected_app_slugs(&owner()).await.unwrap();
    slugs.sort();
    slugs
}

/// What routines count as connected is what chat counts: usable app
/// connections from any source, never a disabled one, a grant needing
/// reauthorization, or a server added by URL.
#[tokio::test]
async fn usable_app_connections_are_connected() {
    let fake = FakeConnectors::new()
        .with_overlay("figma", "https://mcp.figma.com/mcp")
        .with_connection(&owner(), held("linear"))
        .with_connection(&owner(), held("figma"))
        .with_connection(&owner(), held("github"))
        .with_connection(&owner(), held("asana").disabled())
        .with_connection(&owner(), held("notion").needs_reauth())
        .with_connection(
            &owner(),
            FakeConnection::server("https://mcp.example.com/mcp"),
        );
    let apps = apps(&fake);

    assert_eq!(sorted_slugs(&apps).await, ["figma", "github", "linear"]);
    let mut connected = apps.connected(&owner()).await.unwrap();
    connected.sort_by(|a, b| a.app_slug.cmp(&b.app_slug));
    assert_eq!(connected, [app("figma"), app("github"), app("linear")]);
}

/// A flagged owner's connection through Macro Connect counts; an unflagged
/// owner's would not, which the services decide.
#[tokio::test]
async fn a_flagged_owners_connect_connection_is_connected() {
    let fake = FakeConnectors::new()
        .with_connect_app("linear", true)
        .with_macro_connect_enabled(&owner())
        .with_connection(&owner(), held("linear"));

    assert_eq!(sorted_slugs(&apps(&fake)).await, ["linear"]);
}

/// The aliases of one app count as that app.
#[tokio::test]
async fn an_aliased_app_is_connected_under_its_canonical_slug() {
    let fake = FakeConnectors::new().with_connection(&owner(), held("slack_v2"));

    assert_eq!(sorted_slugs(&apps(&fake)).await, ["slack"]);
}

/// A routine may require any catalog app, overlaid ones included: once
/// connected, through whichever source counts, it is connected for the
/// routine as it is for chat. An app the catalog doesn't have is dropped.
#[tokio::test]
async fn a_missing_app_is_requirable_when_it_is_in_the_catalog() {
    let fake = FakeConnectors::new()
        .with_catalog_app("asana")
        .with_overlay("sentry", "https://mcp.sentry.dev/mcp");

    assert_eq!(
        apps(&fake)
            .requirable(
                &owner(),
                vec![
                    app("sentry"),
                    app("asana"),
                    app("not-an-app"),
                    app("Bad Slug")
                ]
            )
            .await
            .unwrap(),
        [app("sentry"), app("asana")]
    );
}

/// A routine saved with an alias requires the app the alias names: a stored
/// `slack_v2` is met by the connection answered as `slack`, and the reverse.
#[tokio::test]
async fn a_required_alias_is_met_by_the_apps_connection() {
    let fake = FakeConnectors::new()
        .with_connection(&owner(), held("slack_v2"))
        .with_connection(&owner(), held("linear"));
    let apps = apps(&fake);

    assert!(apps.all_connected(&owner(), &["slack_v2"]).await.unwrap());
    assert!(
        apps.all_connected(&owner(), &["slack", "linear"])
            .await
            .unwrap()
    );
    assert!(
        !apps
            .all_connected(&owner(), &["slack_v2", "notion"])
            .await
            .unwrap()
    );
    assert!(!apps.all_connected(&owner(), &["Not A Slug"]).await.unwrap());
}

struct PendingRoutineSessions;

impl RoutineSessions for PendingRoutineSessions {
    async fn validate(
        &self,
        _: ValidateRoutineSession,
    ) -> Result<ValidatedRoutineSession, RoutineSessionError> {
        std::future::pending().await
    }

    async fn prepare(
        &self,
        _: PrepareRoutineSession,
    ) -> Result<PreparedRoutineSession, RoutineSessionError> {
        std::future::pending().await
    }

    async fn prompt(
        &self,
        _: PromptRoutineSession,
    ) -> Result<RoutinePromptAccepted, RoutineSessionError> {
        std::future::pending().await
    }

    async fn status(
        &self,
        _: RoutineSessionAction,
    ) -> Result<RoutineActionStatus, RoutineSessionError> {
        std::future::pending().await
    }

    async fn cancel(&self, _: RoutineSessionAction) -> Result<(), RoutineSessionError> {
        std::future::pending().await
    }

    async fn activity(
        &self,
        _: RoutineSessionAction,
    ) -> Result<RoutineActivity, RoutineSessionError> {
        std::future::pending().await
    }

    async fn delete(&self, _: RoutineSessionAction) -> Result<(), RoutineSessionError> {
        std::future::pending().await
    }
}

fn sample_selection() -> ValidateRoutineSession {
    ValidateRoutineSession {
        owner: owner(),
        bot_id: bot_id::BotId::new_from_uuid(uuid::Uuid::now_v7()),
        model: None,
        mcp_servers: Vec::new(),
    }
}

fn sample_action() -> RoutineSessionAction {
    let selection = sample_selection();
    RoutineSessionAction {
        owner: selection.owner,
        bot_id: selection.bot_id,
        session_id: agent_session_core::model::AgentSessionId::new(),
        action_id: agent_runtime_protocol_core::action::AgentActionId::mint(),
    }
}

/// Timeouts match the removed loopback transport: prompt reports delivery
/// unknown so callers never replay it; every other operation fails closed.
#[tokio::test(start_paused = true)]
async fn bounded_routine_sessions_enforce_deadlines_without_prompt_replay() {
    let bounded = BoundedRoutineSessions::new(PendingRoutineSessions);

    let start = tokio::time::Instant::now();
    assert_eq!(
        bounded.validate(sample_selection()).await,
        Err(RoutineSessionError::OperationFailed)
    );
    assert_eq!(start.elapsed(), REQUEST_TIMEOUT);

    let start = tokio::time::Instant::now();
    let action = sample_action();
    assert_eq!(
        bounded
            .prepare(PrepareRoutineSession {
                selection: sample_selection(),
                session_id: action.session_id,
                source: agent_session_core::model::SessionSource::Routine,
                visibility: agent_session_core::model::SessionVisibility::Unlisted,
                origin: trigger_context::TriggerOrigin::Unknown,
                billing: Default::default(),
                instructions: None,
            })
            .await,
        Err(RoutineSessionError::OperationFailed)
    );
    assert_eq!(start.elapsed(), REQUEST_TIMEOUT);

    let start = tokio::time::Instant::now();
    assert_eq!(
        bounded
            .prompt(PromptRoutineSession {
                action: action.clone(),
                prompt: "run".into(),
                context: None,
                withhold_content: false,
            })
            .await,
        Err(RoutineSessionError::PromptDeliveryUnknown)
    );
    assert_eq!(start.elapsed(), REQUEST_TIMEOUT);

    let start = tokio::time::Instant::now();
    assert_eq!(
        bounded.status(action.clone()).await,
        Err(RoutineSessionError::OperationFailed)
    );
    assert_eq!(start.elapsed(), SNAPSHOT_TIMEOUT);

    let start = tokio::time::Instant::now();
    assert_eq!(
        bounded.cancel(action.clone()).await,
        Err(RoutineSessionError::OperationFailed)
    );
    assert_eq!(start.elapsed(), SNAPSHOT_TIMEOUT);

    let start = tokio::time::Instant::now();
    assert_eq!(
        bounded.activity(action.clone()).await,
        Err(RoutineSessionError::OperationFailed)
    );
    assert_eq!(start.elapsed(), SNAPSHOT_TIMEOUT);

    let start = tokio::time::Instant::now();
    assert_eq!(
        bounded.delete(action).await,
        Err(RoutineSessionError::OperationFailed)
    );
    assert_eq!(start.elapsed(), SNAPSHOT_TIMEOUT);
}

#[derive(Default)]
struct CountingRoutineSessions {
    prompts: std::sync::atomic::AtomicUsize,
}

impl RoutineSessions for CountingRoutineSessions {
    async fn validate(
        &self,
        _: ValidateRoutineSession,
    ) -> Result<ValidatedRoutineSession, RoutineSessionError> {
        Ok(ValidatedRoutineSession { managed: true })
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
        self.prompts
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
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
}

/// Oversized prompt commands (> 1 MiB) are rejected with `InvalidCommand`
/// before reaching the inner service, without echoing prompt content.
#[tokio::test]
async fn oversized_prompt_is_rejected_without_dispatch_or_content_in_error() {
    use std::sync::atomic::Ordering;

    let inner = Arc::new(CountingRoutineSessions::default());
    let bounded = BoundedRoutineSessions::new(Arc::clone(&inner));
    let secret = "secret-routine-prompt-content";
    let mut huge_prompt = String::from(secret);
    huge_prompt.push_str(&"x".repeat(MAX_COMMAND_BYTES));

    let error = bounded
        .prompt(PromptRoutineSession {
            action: sample_action(),
            prompt: huge_prompt,
            context: None,
            withhold_content: false,
        })
        .await
        .unwrap_err();
    assert_eq!(error, RoutineSessionError::InvalidCommand);
    assert!(!error.to_string().contains(secret));
    assert_eq!(inner.prompts.load(Ordering::SeqCst), 0);

    // Oversized serialized trigger context is rejected by the same 1 MiB cap.
    let error = bounded
        .prompt(PromptRoutineSession {
            action: sample_action(),
            prompt: "short prompt".into(),
            context: Some(trigger_context::TriggerContext::Routine(
                trigger_context::RoutineContext {
                    routine_id: uuid::Uuid::nil(),
                    name: "Oversized context".into(),
                    owner: trigger_context::ContextPerson {
                        id: owner().to_string(),
                        name: "owner".into(),
                        email: None,
                    },
                    instructions: format!("{secret}{}", "y".repeat(MAX_COMMAND_BYTES)),
                    triggers: Vec::new(),
                    firing: trigger_context::RoutineFiring::Manual {
                        requested_at: chrono::DateTime::UNIX_EPOCH,
                    },
                },
            )),
            withhold_content: false,
        })
        .await
        .unwrap_err();
    assert_eq!(error, RoutineSessionError::InvalidCommand);
    assert!(!error.to_string().contains(secret));
    assert_eq!(inner.prompts.load(Ordering::SeqCst), 0);

    // A normal-sized prompt still dispatches to the inner service.
    let action = sample_action();
    let accepted = bounded
        .prompt(PromptRoutineSession {
            action: action.clone(),
            prompt: "normal prompt".into(),
            context: None,
            withhold_content: false,
        })
        .await
        .unwrap();
    assert_eq!(accepted.action_id, action.action_id);
    assert_eq!(inner.prompts.load(Ordering::SeqCst), 1);
}
