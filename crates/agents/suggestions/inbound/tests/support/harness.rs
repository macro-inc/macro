//! The harness: the service over Postgres and fakes for its other ports.

pub use std::collections::{HashMap, HashSet};
pub use std::sync::{Arc, Mutex};

pub use chrono::Utc;
pub use entity_kind::EntityType;
pub use feature_flags_core::fake::FakeFeatureFlags;
pub use futures::StreamExt as _;
pub use macro_db_migrator::MACRO_DB_MIGRATIONS;
pub use macro_user_id::user_id::MacroUserIdStr;
pub use macro_uuid::Uuid;
pub use model_owner::CreationPrincipal;
pub use sqlx::PgPool;
pub use suggestions_core::check;
pub use suggestions_core::lifecycle::{self, LifecycleEvent};
pub use suggestions_core::model::{
    Accept, AttachDraft, Category, Change, ChangeAction, EntityAction, FeedCounts,
    GenerationSession, GenerationTrigger, KindName, NewSuggestion, ResolveReason,
    RetireSuggestionRequest, RewriteSuggestion, RoutineSentencePart, RoutineText, RunMode,
    RunReport, SessionKind, Suggestion, SuggestionCaller, SuggestionContent, SuggestionDraft,
    SuggestionError, SuggestionFeed, SuggestionKind, SuggestionState, SuggestionStatus,
    SuggestionWriteOutcome, SuggestionsReview, Target, Waiting,
};
pub use suggestions_core::ports::{
    FoundDraft, GenerationSessions, Limits, ReplyWaits, RequestSessions, RoutineSuggestions,
    RunSessions, SuggestionAccess, SuggestionApi, SuggestionAudience, SuggestionDrafts,
    SuggestionRepo, Written,
};
pub use suggestions_core::prompt;
pub use suggestions_core::service::*;
pub use suggestions_core::topic::{NameTopic, TopicChange, name_topics_from};
pub use suggestions_outbound::pg_suggestion_repo::PgSuggestionRepo;
pub use {
    feature_flags_core::FeatureFlags, feature_flags_core::FlagSnapshot,
    feature_flags_core::FlagValue,
};

/// A person who can own suggestions.
pub async fn insert_user(pool: &PgPool, id: &str) {
    let macro_user_id = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)"#,
        macro_user_id,
        id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
        id,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

pub const OWNER: &str = "macro|suggestions-owner@macro.com";
pub const OTHER: &str = "macro|suggestions-other@macro.com";

pub fn user(id: &'static str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap()
}

/// Items the person can open: all but those named in `denied`; those in
/// `failing` can't be checked. A part is its item's when its id starts with
/// the item's.
#[derive(Default)]
pub struct FakeAccess {
    pub denied: Mutex<HashSet<String>>,
    pub failing: Mutex<HashSet<String>>,
    /// Parts since deleted.
    pub deleted: Mutex<HashSet<String>>,
    /// Items asked about, in order, a question for each.
    pub asked: Mutex<Vec<String>>,
}

/// The access check couldn't answer.
#[derive(Debug, thiserror::Error)]
#[error("the access check is down")]
pub struct AccessDown;

impl SuggestionAccess for FakeAccess {
    type Err = AccessDown;

    async fn can_view(&self, _: &MacroUserIdStr<'_>, target: &Target) -> Result<bool, Self::Err> {
        self.asked.lock().unwrap().push(target.entity_id.clone());
        if self.failing.lock().unwrap().contains(&target.entity_id) {
            return Err(AccessDown);
        }
        Ok(!self.denied.lock().unwrap().contains(&target.entity_id))
    }

    async fn is_part_of(&self, target: &Target, part: &str) -> Result<bool, Self::Err> {
        Ok(part.starts_with(&target.entity_id) && !self.deleted.lock().unwrap().contains(part))
    }
}

/// Unsent email drafts: draft → (whose own inbox it is in, its thread).
#[derive(Default)]
pub struct FakeDrafts(pub Mutex<HashMap<Uuid, (&'static str, Uuid)>>);

impl FakeDrafts {
    /// A new draft of `owner`'s in `thread`.
    pub fn write(&self, owner: &'static str, thread: Uuid) -> Uuid {
        let draft = Uuid::now_v7();
        self.0.lock().unwrap().insert(draft, (owner, thread));
        draft
    }

    /// The person deletes `draft`.
    pub fn delete(&self, draft: Uuid) {
        self.0.lock().unwrap().remove(&draft);
    }
}

impl SuggestionDrafts for FakeDrafts {
    type Err = std::convert::Infallible;

    async fn email_draft(
        &self,
        user: &MacroUserIdStr<'_>,
        draft: Uuid,
    ) -> Result<Option<FoundDraft>, Self::Err> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .get(&draft)
            .filter(|(owner, _)| *owner == user.as_ref())
            .map(|(_, thread)| FoundDraft {
                thread: *thread,
                preview: Some(DRAFT_PREVIEW.to_owned()),
            }))
    }

    async fn unsent_email_drafts(
        &self,
        user: &MacroUserIdStr<'_>,
        drafts: &[Uuid],
    ) -> Result<HashSet<Uuid>, Self::Err> {
        let held = self.0.lock().unwrap();
        Ok(drafts
            .iter()
            .filter(|draft| {
                held.get(draft)
                    .is_some_and(|(owner, _)| *owner == user.as_ref())
            })
            .copied()
            .collect())
    }
}

/// What every fake draft says.
pub const DRAFT_PREVIEW: &str = "Thanks, see you Monday";

/// Who each item waits on the person for, by item id; items in `failing`
/// can't be read.
#[derive(Default)]
pub struct FakeWaits {
    pub waiting: Mutex<HashMap<String, Waiting>>,
    pub failing: Mutex<HashSet<String>>,
}

#[async_trait::async_trait]
impl ReplyWaits for FakeWaits {
    async fn waiting(
        &self,
        _: &MacroUserIdStr<'_>,
        target: &Target,
    ) -> Result<Option<Waiting>, rootcause::Report> {
        if self.failing.lock().unwrap().contains(&target.entity_id) {
            return Err(rootcause::report!("the item is unreadable"));
        }
        Ok(self.waiting.lock().unwrap().get(&target.entity_id).cloned())
    }
}

/// A request's code-mode invocation id is its session's id.
pub struct SameSession;

#[async_trait::async_trait]
impl RequestSessions for SameSession {
    async fn session_of(&self, correlation: Uuid) -> Result<Option<Uuid>, rootcause::Report> {
        Ok(Some(correlation))
    }
}

/// Generation sessions as their rows in the database say, as the
/// generation crate's adapter reads them.
pub struct RowSessions(pub PgPool);

#[async_trait::async_trait]
impl GenerationSessions for RowSessions {
    async fn open_session(
        &self,
        session: Uuid,
    ) -> Result<Option<GenerationSession>, rootcause::Report> {
        let row = sqlx::query!(
            r#"SELECT session_id, generation_id, user_id, kind FROM suggestion_generation_session
               WHERE session_id = $1 AND cleanup = 'open'"#,
            session,
        )
        .fetch_optional(&self.0)
        .await
        .unwrap();
        Ok(row.map(|row| GenerationSession {
            session: row.session_id,
            generation: row.generation_id,
            user: MacroUserIdStr::try_from(row.user_id).unwrap(),
            kind: row.kind.parse().unwrap(),
            surfaces: Vec::new(),
            trace_id: None,
        }))
    }

    async fn undeleted(&self, session: Uuid) -> Result<bool, rootcause::Report> {
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM suggestion_generation_session
                   WHERE session_id = $1 AND cleanup <> 'deleted') AS "undeleted!""#,
            session,
        )
        .fetch_one(&self.0)
        .await
        .unwrap())
    }
}

/// Who read their feed, in which zone.
#[derive(Default)]
pub struct FakeAudience(pub Mutex<Vec<(String, String)>>);

#[async_trait::async_trait]
impl SuggestionAudience for FakeAudience {
    async fn seen(
        &self,
        user: &MacroUserIdStr<'_>,
        timezone: &str,
        _: chrono::DateTime<Utc>,
    ) -> Result<(), rootcause::Report> {
        self.0
            .lock()
            .unwrap()
            .push((user.as_ref().to_owned(), timezone.to_owned()));
        Ok(())
    }
}

/// Routine suggestions: those dismissed through the port, and how the ones
/// the test words read, in the zones they were asked for. Reading fails
/// while `unreadable` is set.
#[derive(Default)]
pub struct FakeRoutineSuggestions {
    pub dismissed: Mutex<Vec<Uuid>>,
    pub texts: Mutex<HashMap<Uuid, RoutineText>>,
    pub zones: Mutex<Vec<chrono_tz::Tz>>,
    pub unreadable: std::sync::atomic::AtomicBool,
}

#[async_trait::async_trait]
impl RoutineSuggestions for FakeRoutineSuggestions {
    async fn dismiss_suggestion(
        &self,
        _: &MacroUserIdStr<'static>,
        suggestion: Uuid,
    ) -> Result<bool, rootcause::Report> {
        self.dismissed.lock().unwrap().push(suggestion);
        Ok(true)
    }

    async fn texts(
        &self,
        _: &MacroUserIdStr<'static>,
        suggestions: &[Uuid],
        timezone: chrono_tz::Tz,
    ) -> Result<Vec<(Uuid, RoutineText)>, rootcause::Report> {
        self.zones.lock().unwrap().push(timezone);
        if self.unreadable.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(rootcause::report!("routine suggestions are unreadable"));
        }
        let texts = self.texts.lock().unwrap();
        Ok(suggestions
            .iter()
            .filter_map(|id| Some((*id, texts.get(id)?.clone())))
            .collect())
    }
}

pub type Service = SuggestionService<PgSuggestionRepo, FakeAccess, FakeDrafts, FakeFeatureFlags>;

pub struct Harness {
    pub service: Service,
    pub access: Arc<FakeAccess>,
    pub drafts: Arc<FakeDrafts>,
    pub waits: Arc<FakeWaits>,
    pub audience: Arc<FakeAudience>,
    pub routines: Arc<FakeRoutineSuggestions>,
    pub pool: PgPool,
}

pub async fn harness(pool: PgPool, flag: bool) -> Harness {
    for id in [OWNER, OTHER] {
        insert_user(&pool, id).await;
    }
    let mut flags = FakeFeatureFlags::default();
    for id in [OWNER, OTHER] {
        flags.set(
            user(id),
            Ok(FlagSnapshot::new([(
                SUGGESTIONS_FLAG.to_owned(),
                FlagValue::Boolean(flag),
            )])),
        );
    }
    let access = Arc::new(FakeAccess::default());
    let drafts = Arc::new(FakeDrafts::default());
    let waits = Arc::new(FakeWaits::default());
    let audience = Arc::new(FakeAudience::default());
    let routines = Arc::new(FakeRoutineSuggestions::default());
    Harness {
        service: SuggestionService::new(
            Arc::new(PgSuggestionRepo::new(pool.clone())),
            Arc::clone(&access),
            Arc::clone(&drafts),
            Arc::new(SameSession),
            Arc::new(RowSessions(pool.clone())),
            audience.clone(),
            routines.clone(),
            Some(flags),
        )
        .with_reply_waits(waits.clone()),
        access,
        drafts,
        waits,
        audience,
        routines,
        pool,
    }
}

pub fn principal(id: &'static str) -> CreationPrincipal {
    CreationPrincipal::User(user(id))
}

pub fn prompt_suggestion(key: &str, title: &str) -> NewSuggestion {
    NewSuggestion {
        kind: KindName::Prompt,
        dedup_key: key.to_owned(),
        title: title.to_owned(),
        summary: "Three supplier quotes arrived this week.".to_owned(),
        importance: 70,
        categories: vec![Category::SaveMoney, Category::SaveMoney],
        topic: TopicChange::Keep,
        appearance: None,
        about: vec![Target {
            entity_type: EntityType::EmailThread,
            entity_id: "thread-1".to_owned(),
            part_id: None,
        }],
        prompt: Some("Compare the supplier quotes in my inbox and list the cheapest.".to_owned()),
        run_mode: Some(RunMode::Background),
        sends: None,
        action: None,
        reason: None,
    }
}

pub fn entity_suggestion(key: &str) -> NewSuggestion {
    NewSuggestion {
        kind: KindName::Entity,
        dedup_key: key.to_owned(),
        title: "Reply to the venue".to_owned(),
        summary: "They asked for a headcount by Friday.".to_owned(),
        importance: 80,
        categories: vec![Category::Important],
        topic: TopicChange::Keep,
        appearance: None,
        about: vec![Target {
            entity_type: EntityType::EmailThread,
            entity_id: "thread-2".to_owned(),
            part_id: None,
        }],
        prompt: None,
        run_mode: None,
        sends: None,
        action: Some(EntityAction::Reply),
        reason: None,
    }
}

/// An entity suggestion to look at an item: done once opened.
pub fn review_suggestion(key: &str) -> NewSuggestion {
    NewSuggestion {
        title: "Read the venue contract".to_owned(),
        summary: "The venue sent its contract.".to_owned(),
        action: Some(EntityAction::Review),
        ..entity_suggestion(key)
    }
}

/// `suggestion` as the feed shows it to a person who hasn't opened it since
/// it was proposed.
pub fn as_new(suggestion: &Suggestion) -> Suggestion {
    Suggestion {
        is_new: true,
        ..suggestion.clone()
    }
}

/// Accepting `suggestion` as it was read.
pub fn shown(suggestion: &Suggestion) -> Accept {
    Accept {
        shown_updated_at: suggestion.updated_at,
        by_person: false,
    }
}

impl Harness {
    /// The person accepts suggestion `id` in the app, as it is now.
    pub async fn accept(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> Result<(), SuggestionError> {
        let shown = PgSuggestionRepo::new(self.pool.clone())
            .suggestion(user, id)
            .await
            .unwrap()
            .map_or_else(Utc::now, |suggestion| suggestion.updated_at);
        self.service
            .accept(
                user,
                SuggestionCaller::User,
                id,
                Accept {
                    shown_updated_at: shown,
                    by_person: true,
                },
            )
            .await
    }

    /// An open session of `kind` in `owner`'s running generation, started
    /// when none is running.
    pub async fn session(&self, owner: &str, kind: &str) -> Uuid {
        sqlx::query!(
            r#"INSERT INTO suggestion_generation (id, user_id, trigger, status, started_at)
               VALUES ($1, $2, 'nightly', 'generating', now())
               ON CONFLICT (user_id) WHERE status = 'generating' DO NOTHING"#,
            Uuid::now_v7(),
            owner,
        )
        .execute(&self.pool)
        .await
        .unwrap();
        let generation = sqlx::query_scalar!(
            "SELECT id FROM suggestion_generation WHERE user_id = $1 AND status = 'generating'",
            owner,
        )
        .fetch_one(&self.pool)
        .await
        .unwrap();
        let session = Uuid::now_v7();
        sqlx::query!(
            r#"INSERT INTO suggestion_generation_session
                 (session_id, generation_id, user_id, agent_id, kind, opened_at)
               VALUES ($1, $2, $3, 'agent', $4, now())"#,
            session,
            generation,
            owner,
            kind,
        )
        .execute(&self.pool)
        .await
        .unwrap();
        session
    }

    pub async fn close(&self, session: Uuid) {
        sqlx::query!(
            r#"UPDATE suggestion_generation_session
               SET cleanup = 'deleted', ending = 'finished', ended_at = now(), cleanup_at = now()
               WHERE session_id = $1"#,
            session,
        )
        .execute(&self.pool)
        .await
        .unwrap();
        sqlx::query!(
            r#"UPDATE suggestion_generation SET status = 'ready'
               WHERE id = (SELECT generation_id FROM suggestion_generation_session WHERE session_id = $1)"#,
            session,
        )
        .execute(&self.pool)
        .await
        .unwrap();
    }

    pub async fn suggest(&self, session: Uuid, request: NewSuggestion) -> SuggestionWriteOutcome {
        self.service
            .suggest(&principal(OWNER), Some(session), request)
            .await
            .unwrap()
    }

    pub async fn changes(&self, suggestion: Uuid) -> Vec<(String, Option<String>)> {
        sqlx::query!(
            "SELECT action, reason FROM suggestion_change WHERE subject_id = $1 ORDER BY created_at, id",
            suggestion,
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
        .into_iter()
        .map(|row| (row.action, row.reason))
        .collect()
    }
}
