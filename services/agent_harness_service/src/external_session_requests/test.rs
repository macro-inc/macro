use std::sync::{Arc, Mutex};

use agent_session::domain::model::{AgentSessionId, SessionVisibility};
use agent_session::testing::{InMemoryAgentSessionRepo, test_agent_session};
use bot_id::BotId;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_event_broker::{EventBrokerError, MacroEvent};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

use super::*;

const HARNESS_OWNER: &str = "macro|harness-owner@example.com";

/// The trigger topic, with the runtime on its far side: it records what was
/// published and, when the runtime is up, creates the session it was asked
/// for the way macrod does.
#[derive(Clone, Default)]
struct Topic {
    published: Arc<Mutex<Vec<String>>>,
    runtime: Option<(InMemoryAgentSessionRepo, AgentSession)>,
    /// How long the topic takes to acknowledge a publish.
    acknowledge_after: Duration,
}

impl MacroEventBroker for Topic {
    fn send_event<E: MacroEvent + ?Sized>(
        &self,
        event: &E,
    ) -> Result<tokio::task::JoinHandle<Result<(), EventBrokerError>>, EventBrokerError> {
        self.published
            .lock()
            .unwrap()
            .push(serde_json::to_string(event.event())?);
        if let Some((sessions, session)) = &self.runtime {
            sessions.insert_session(session.clone());
        }
        let acknowledge_after = self.acknowledge_after;
        Ok(tokio::spawn(async move {
            tokio::time::sleep(acknowledge_after).await;
            Ok(())
        }))
    }
}

struct Fixture {
    pool: PgPool,
    sessions: InMemoryAgentSessionRepo,
    bot: Uuid,
    harness: Uuid,
}

impl Fixture {
    /// A bot bound to a paired harness that has never connected.
    async fn new(pool: PgPool) -> Self {
        let harness = Uuid::now_v7();
        sqlx::query!(
            r#"
            INSERT INTO harnesses (id, name, owner_user_id, created_by)
            VALUES ($1, 'laptop', $2, $2)
            "#,
            harness,
            HARNESS_OWNER,
        )
        .execute(&pool)
        .await
        .unwrap();
        let bot = Uuid::now_v7();
        sqlx::query!(
            r#"
            INSERT INTO bots (id, kind, owner_user_id, name, handle, has_agent)
            VALUES ($1, 'owned', $2, 'Agent', $3, true)
            "#,
            bot,
            HARNESS_OWNER,
            format!("agent-{bot}"),
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query!(
            r#"
            INSERT INTO agent_configs (bot_id, instructions, harness, default_model, channel_scope, harness_id, is_coding)
            VALUES ($1, 'prompt', 'macrod', 'default', 'all', $2, true)
            "#,
            bot,
            harness,
        )
        .execute(&pool)
        .await
        .unwrap();
        Self {
            pool,
            sessions: InMemoryAgentSessionRepo::new(),
            bot,
            harness,
        }
    }

    async fn connect(&self) {
        sqlx::query!(
            r#"
            INSERT INTO harness_runtime_connection (harness_id, id, replica_id, lease_expires_at)
            VALUES ($1, $2, $3, now() + interval '30 seconds')
            "#,
            self.harness,
            Uuid::now_v7(),
            Uuid::now_v7(),
        )
        .execute(&self.pool)
        .await
        .unwrap();
    }

    fn request(&self) -> RequestedExternalSession {
        RequestedExternalSession {
            session_id: AgentSessionId::new(),
            bot_id: BotId::new_from_uuid(self.bot),
            owner: requester(),
            model: None,
            repo_url: None,
            source: SessionSource::Routine,
            visibility: SessionVisibility::Unlisted,
            origin: Default::default(),
            answer_by: Instant::now() + Duration::from_secs(1),
            offline: OfflineRuntime::Refuse,
        }
    }

    /// The session the runtime creates for `request`.
    fn created(&self, request: &RequestedExternalSession) -> AgentSession {
        let mut session = test_agent_session(request.session_id);
        session.bot_id = request.bot_id;
        session.owner_id = Owner::User(request.owner.clone());
        session
    }

    fn requests(
        &self,
        topic: &Topic,
    ) -> BrokerExternalSessionRequests<Topic, InMemoryAgentSessionRepo> {
        BrokerExternalSessionRequests::new(
            topic.clone(),
            self.sessions.clone(),
            PgHarnessRepo::new(self.pool.clone()),
        )
    }
}

fn requester() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("requester@example.com").unwrap()
}

/// An offline machine cannot hear the request: it is refused at once, and
/// nothing is published for a runtime that is not there.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_offline_harness_is_refused_without_asking(pool: PgPool) {
    let fx = Fixture::new(pool).await;
    let topic = Topic::default();
    let started = std::time::Instant::now();

    let error = fx.requests(&topic).request(fx.request()).await.unwrap_err();

    assert!(matches!(error, AgentSessionError::RuntimeUnavailable(_)));
    assert!(started.elapsed() < Duration::from_secs(1));
    assert!(topic.published.lock().unwrap().is_empty());
}

/// A connected machine is asked, addressed as its harness's owner, and its
/// session comes back with the routine's origin on it.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_connected_harness_is_asked_and_its_session_returned(pool: PgPool) {
    let fx = Fixture::new(pool).await;
    fx.connect().await;
    let request = fx.request();
    let topic = Topic {
        runtime: Some((fx.sessions.clone(), fx.created(&request))),
        ..Default::default()
    };

    let session = fx.requests(&topic).request(request.clone()).await.unwrap();

    assert_eq!(session.id, request.session_id);
    assert_eq!(session.source, SessionSource::Routine);
    let published = topic.published.lock().unwrap();
    assert_eq!(published.len(), 1);
    assert!(published[0].contains(&format!("\"runtime_user\":\"{HARNESS_OWNER}\"")));
}

/// A connected machine that never creates the session is waited on for the
/// caller's deadline, not the composer's.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_silent_runtime_is_waited_on_for_the_callers_deadline(pool: PgPool) {
    let fx = Fixture::new(pool).await;
    fx.connect().await;
    let topic = Topic::default();
    let started = std::time::Instant::now();

    let error = fx.requests(&topic).request(fx.request()).await.unwrap_err();

    assert!(matches!(error, AgentSessionError::RuntimeUnavailable(_)));
    let waited = started.elapsed();
    assert!(waited >= Duration::from_secs(1), "{waited:?}");
    assert!(waited < Duration::from_secs(10), "{waited:?}");
    assert_eq!(topic.published.lock().unwrap().len(), 1);
}

/// A bot bound to no harness may be served by a webhook or an SDK runtime,
/// which has no presence to read: it is still asked.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_bot_without_a_harness_is_still_asked(pool: PgPool) {
    let fx = Fixture::new(pool).await;
    sqlx::query!(
        "UPDATE agent_configs SET harness_id = NULL WHERE bot_id = $1",
        fx.bot,
    )
    .execute(&fx.pool)
    .await
    .unwrap();
    let request = fx.request();
    let topic = Topic {
        runtime: Some((fx.sessions.clone(), fx.created(&request))),
        ..Default::default()
    };

    fx.requests(&topic).request(request).await.unwrap();

    let published = topic.published.lock().unwrap();
    assert_eq!(published.len(), 1);
    assert!(!published[0].contains("runtime_user"));
}

/// Someone waiting on the answer is not refused over an offline machine: a
/// daemon that reconnects replays the requests it missed.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_offline_harness_is_still_asked_when_someone_waits(pool: PgPool) {
    let fx = Fixture::new(pool).await;
    let request = RequestedExternalSession {
        source: SessionSource::User,
        offline: OfflineRuntime::Ask,
        ..fx.request()
    };
    let topic = Topic {
        runtime: Some((fx.sessions.clone(), fx.created(&request))),
        ..Default::default()
    };

    let session = fx.requests(&topic).request(request.clone()).await.unwrap();

    assert_eq!(session.id, request.session_id);
    assert_eq!(topic.published.lock().unwrap().len(), 1);
}

/// A slow publish comes out of the caller's deadline, not on top of it, so
/// a routine is still refused before its route cuts it off.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_slow_publish_counts_against_the_callers_deadline(pool: PgPool) {
    let fx = Fixture::new(pool).await;
    fx.connect().await;
    let topic = Topic {
        acknowledge_after: Duration::from_secs(5),
        ..Default::default()
    };
    let started = std::time::Instant::now();

    let error = fx.requests(&topic).request(fx.request()).await.unwrap_err();

    assert!(matches!(error, AgentSessionError::RuntimeUnavailable(_)));
    let waited = started.elapsed();
    assert!(waited >= Duration::from_secs(1), "{waited:?}");
    assert!(waited < Duration::from_secs(3), "{waited:?}");
}

/// The reads before the request also keep to the caller's deadline. One
/// that outlasts it asks nothing of the runtime and does not blame it.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_read_that_outlasts_the_callers_deadline_asks_nothing(pool: PgPool) {
    let fx = Fixture::new(pool).await;
    fx.connect().await;
    let topic = Topic::default();
    let request = RequestedExternalSession {
        // Already past, so the timer fires as soon as the presence lookup
        // waits on Postgres; a deadline of now could still race a fast read.
        answer_by: Instant::now() - Duration::from_secs(1),
        ..fx.request()
    };

    let error = fx.requests(&topic).request(request).await.unwrap_err();

    assert!(matches!(error, AgentSessionError::Unknown(_)), "{error:?}");
    assert!(topic.published.lock().unwrap().is_empty());
}

/// A caller that cuts the request off at its own deadline, as a routine's run
/// does, hands the requester that same instant: the requester's refusal lands
/// on the same timer tick and wins, so the caller learns the runtime did not
/// answer and the span records why.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_caller_cut_off_at_the_same_deadline_hears_the_refusal(pool: PgPool) {
    let fx = Fixture::new(pool).await;
    fx.connect().await;
    let topic = Topic::default();
    let request = fx.request();
    let deadline = request.answer_by;

    let answered = tokio::time::timeout_at(deadline, fx.requests(&topic).request(request)).await;

    let error = answered
        .expect("the requester answers before its caller cuts it off")
        .unwrap_err();
    assert!(
        matches!(error, AgentSessionError::RuntimeUnavailable(_)),
        "{error:?}"
    );
    assert_eq!(topic.published.lock().unwrap().len(), 1);
}
