//! Background runs, through the service: starting one, and moving it along
//! from its session's lifecycle events and the reconcile sweep.

pub use suggestions_core::model::{
    RunReport, RunStartError, SessionReadError, SessionState, StoredRun,
};
pub use suggestions_core::ports::{RunEventOutcome, RunsReconciled, SuggestionRuns};
pub use suggestions_core::run::{Advanced, RunStateName, SessionEvent, SessionNews};

pub use super::*;

/// How the fake's next start goes.
#[derive(Default, Clone, Copy, PartialEq)]
pub enum StartsAs {
    #[default]
    Started,
    NotStarted,
    Uncertain,
}

/// A run the fake started.
#[derive(Clone)]
pub struct Started {
    pub session: Uuid,
    pub action: Uuid,
    pub prompt: String,
}

/// Run sessions whose state the test sets, recording what they started,
/// stopped and deleted. A session with no state set is missing; one in
/// `unreadable` exists but can't be read. A stopped session's turn ends
/// unfinished, unless `stops_ignored`.
#[derive(Default)]
pub struct FakeRuns {
    pub started: Mutex<Vec<Started>>,
    pub state: Mutex<HashMap<Uuid, SessionState>>,
    pub unreadable: Mutex<HashSet<Uuid>>,
    pub stopped: Mutex<Vec<Uuid>>,
    pub stops_ignored: std::sync::atomic::AtomicBool,
    pub deleted: Mutex<Vec<Uuid>>,
    pub delete_fails: std::sync::atomic::AtomicBool,
    pub starts_as: Mutex<StartsAs>,
    /// When set, the next start says it began, then waits to be let through
    /// before its session opens.
    pub start_gate: Mutex<Option<StartGate>>,
}

/// Holds a start open: `entered` hears it began, `proceed` lets it go on.
pub struct StartGate {
    pub entered: tokio::sync::oneshot::Sender<()>,
    pub proceed: tokio::sync::oneshot::Receiver<()>,
}

impl FakeRuns {
    pub fn set(&self, session: Uuid, state: SessionState) {
        self.state.lock().unwrap().insert(session, state);
    }

    pub fn started(&self) -> Vec<Started> {
        self.started.lock().unwrap().clone()
    }

    pub fn last(&self) -> Started {
        self.started().pop().unwrap()
    }
}

#[async_trait::async_trait]
impl RunSessions for FakeRuns {
    async fn start(&self, run: &StoredRun, prompt: &str) -> Result<(), RunStartError> {
        let gate = self.start_gate.lock().unwrap().take();
        if let Some(gate) = gate {
            let _ = gate.entered.send(());
            let _ = gate.proceed.await;
        }
        let starts_as = *self.starts_as.lock().unwrap();
        if starts_as == StartsAs::NotStarted {
            return Err(RunStartError::NotStarted(rootcause::report!(
                "the session didn't open"
            )));
        }
        self.started.lock().unwrap().push(Started {
            session: run.session,
            action: run.action,
            prompt: prompt.to_owned(),
        });
        self.set(run.session, SessionState::Running);
        if starts_as == StartsAs::Uncertain {
            return Err(RunStartError::Uncertain(rootcause::report!(
                "the prompt's answer was lost"
            )));
        }
        Ok(())
    }

    async fn state(&self, run: &StoredRun) -> Result<SessionState, SessionReadError> {
        if self.unreadable.lock().unwrap().contains(&run.session) {
            return Err(SessionReadError::Unreadable(rootcause::report!(
                "the session service is down"
            )));
        }
        self.state
            .lock()
            .unwrap()
            .get(&run.session)
            .copied()
            .ok_or(SessionReadError::Missing)
    }

    /// A document, twice, and the session itself: what the run made, once each.
    async fn produced(&self, run: &StoredRun) -> Result<Vec<Target>, rootcause::Report> {
        Ok(vec![
            comparison_doc(),
            comparison_doc(),
            session_target(run.session),
        ])
    }

    async fn stop(&self, run: &StoredRun) -> Result<(), rootcause::Report> {
        self.stopped.lock().unwrap().push(run.session);
        if !self.stops_ignored.load(std::sync::atomic::Ordering::SeqCst) {
            self.set(run.session, SessionState::Failed);
        }
        Ok(())
    }

    async fn delete(&self, run: &StoredRun) -> Result<(), rootcause::Report> {
        if self.delete_fails.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(rootcause::report!("the session wasn't deleted"));
        }
        self.deleted.lock().unwrap().push(run.session);
        self.state.lock().unwrap().remove(&run.session);
        Ok(())
    }
}

pub const RUN_AGENT: Uuid = Uuid::from_u128(0xa2a2);

pub fn comparison_doc() -> Target {
    Target {
        entity_type: EntityType::Document,
        entity_id: "comparison-doc".to_owned(),
        part_id: None,
    }
}

pub fn session_target(session: Uuid) -> Target {
    Target {
        entity_type: EntityType::AgentSession,
        entity_id: session.to_string(),
        part_id: None,
    }
}

/// A harness whose service runs background suggestions in a [`FakeRuns`].
pub async fn run_harness(pool: PgPool) -> (Harness, Arc<FakeRuns>) {
    let mut h = harness(pool, true).await;
    let runs = Arc::new(FakeRuns::default());
    h.service = h.service.with_runs(runs.clone(), RUN_AGENT);
    (h, runs)
}

impl Harness {
    /// A background prompt suggestion of the person's, from a suggestions
    /// session.
    pub async fn background(&self, key: &str) -> Suggestion {
        let session = self.session(OWNER, "suggestions").await;
        self.suggest(
            session,
            prompt_suggestion(key, "Compare the supplier quotes"),
        )
        .await
        .suggestion
        .unwrap()
    }

    /// Suggestion `id` as the person's feed shows it, open or done.
    pub async fn in_feed(&self, id: Uuid) -> Option<Suggestion> {
        let feed = self
            .service
            .feed(&user(OWNER), SuggestionCaller::User, None, None)
            .await
            .unwrap();
        feed.suggestions
            .into_iter()
            .chain(feed.done.into_iter().flatten())
            .find(|suggestion| suggestion.id == id)
    }

    /// Suggestion `id` as stored.
    pub async fn stored(&self, id: Uuid) -> Suggestion {
        PgSuggestionRepo::new(self.pool.clone())
            .suggestion(&user(OWNER), id)
            .await
            .unwrap()
            .unwrap()
    }

    /// Where run `session` is, as stored.
    pub async fn run_state(&self, session: Uuid) -> RunStateName {
        PgSuggestionRepo::new(self.pool.clone())
            .run(session)
            .await
            .unwrap()
            .unwrap()
            .state
            .name()
    }

    /// Suggestions session `session` rewrites suggestion `id` with `change`.
    pub async fn rewrite_as(
        &self,
        session: Uuid,
        id: Uuid,
        change: RewriteSuggestion,
    ) -> SuggestionWriteOutcome {
        self.service
            .rewrite(
                &principal(OWNER),
                Some(session),
                id,
                RewriteSuggestion {
                    reason: "Things moved".to_owned(),
                    ..change
                },
            )
            .await
            .unwrap()
    }

    pub async fn reconcile(&self) -> RunsReconciled {
        self.service.reconcile_runs().await.unwrap()
    }

    /// One sweep moves run `session`, and only it, to `to`.
    pub async fn sweeps_to(&self, session: Uuid, to: RunStateName) {
        let expected = RunsReconciled {
            checked: 1,
            moved: 1,
            settled: usize::from(to.is_settled()),
            failed: 0,
        };
        assert_eq!(self.reconcile().await, expected, "to {to:?}");
        assert_eq!(self.run_state(session).await, to);
    }

    pub async fn news(&self, session: Uuid, news: SessionNews) -> RunEventOutcome {
        self.service
            .on_session_event(SessionEvent { session, news })
            .await
            .unwrap()
    }
}

/// Age every run as if it started, and entered its state, `by` earlier.
pub async fn age_runs(pool: &PgPool, by: chrono::Duration) {
    sqlx::query!(
        r#"UPDATE suggestion_run
           SET started_at = started_at - $1::interval,
               state_changed_at = state_changed_at - $1::interval"#,
        sqlx::postgres::types::PgInterval::try_from(by).unwrap(),
    )
    .execute(pool)
    .await
    .unwrap();
}

pub const STAYED: RunsReconciled = RunsReconciled {
    checked: 1,
    moved: 0,
    settled: 0,
    failed: 0,
};
