//! Draft reply: Macro writes the reply a person would send to the latest message
//! of one of their own email threads, and saves it as an ordinary unsent reply
//! draft, recorded as Macro's. A click in Mail asks for one; the Focus worker
//! asks ahead of time for threads that need a reply, when the person turned
//! that on. A draft that already exists is never replaced or edited.

use chrono::{DateTime, NaiveDate, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use std::future::Future;
use tracing::field::Empty;
use upstream_error::UpstreamError;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Most drafts written ahead of time for one person in a day; past it only a
/// click writes one.
pub const AHEAD_DRAFTS_PER_DAY: u32 = 20;
/// The thread's newest messages the writer reads.
pub const CONTEXT_MESSAGES: usize = 10;
/// Characters of each message the writer reads.
pub const MESSAGE_CHARS: usize = 4_000;
/// Characters of a subject or a sender's name the writer reads.
const LINE_CHARS: usize = 300;
/// How long a write that never finished (its process stopped) keeps its
/// message claimed: past the whole wait on the writer.
pub const WRITE_CLAIM_SECONDS: i64 = 120;
/// Longest model id a setting stores.
const MODEL_ID_CHARS: usize = 200;

/// Who asked for a draft.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    strum::IntoStaticStr,
    strum::EnumString,
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum DraftReplyTrigger {
    /// The person pressed Draft reply.
    Click,
    /// The Focus worker, for a thread that needs a reply.
    Ahead,
}

/// A model a person chose for drafts: a `provider/model` id from the chat
/// catalog. Whether their plan offers it is the writer's call.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
#[schema(value_type = String)]
#[serde(try_from = "String", into = "String")]
pub struct DraftModelId(String);

/// A model id that isn't `provider/model` in printable ASCII.
#[derive(Debug, thiserror::Error)]
#[error("not a model id")]
pub struct InvalidModelId;

impl TryFrom<String> for DraftModelId {
    type Error = InvalidModelId;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let valid = value.len() <= MODEL_ID_CHARS
            && value
                .split_once('/')
                .is_some_and(|(provider, model)| !provider.is_empty() && !model.is_empty())
            && value.bytes().all(|byte| byte.is_ascii_graphic());
        valid.then_some(Self(value)).ok_or(InvalidModelId)
    }
}

impl From<DraftModelId> for String {
    fn from(id: DraftModelId) -> Self {
        id.0
    }
}

impl DraftModelId {
    /// The id as stored and sent to the writer.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A person's Draft reply settings. An absent model means the free model,
/// recorded but never billed.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema,
)]
pub struct DraftReplySettings {
    /// The model that writes a draft when the person presses Draft reply.
    pub click_model: Option<DraftModelId>,
    /// Whether Focus threads that need a reply are drafted ahead of time.
    pub ahead_enabled: bool,
    /// The model that writes drafts ahead of time.
    pub ahead_model: Option<DraftModelId>,
}

/// A reply draft Macro wrote, as the thread shows it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct DraftReplyOrigin {
    /// The draft.
    pub draft_id: Uuid,
    /// Who asked for it.
    pub trigger: DraftReplyTrigger,
}

/// An address on a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyAddress {
    /// The address.
    pub email: String,
    /// Its display name.
    pub name: Option<String>,
}

/// One message of a thread, as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyThreadMessage {
    /// The message.
    pub id: Uuid,
    /// Whether the inbox's owner sent it.
    pub from_owner: bool,
    /// Its sender.
    pub from: Option<ReplyAddress>,
    /// Its To recipients.
    pub to: Vec<ReplyAddress>,
    /// Its Cc recipients.
    pub cc: Vec<ReplyAddress>,
    /// When it was written.
    pub written_at: DateTime<Utc>,
    /// Its plain-text body, or its snippet when it has none.
    pub text: String,
}

/// A thread in one of the person's own inboxes, with its newest messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyThread {
    /// The thread.
    pub thread_id: Uuid,
    /// The inbox it is in.
    pub link_id: Uuid,
    /// The inbox's address, left out of the reply's recipients.
    pub owner_email: String,
    /// The latest message's subject.
    pub subject: Option<String>,
    /// Whether any unsent draft is in the thread.
    pub has_unsent_draft: bool,
    /// Its newest non-draft messages, oldest first: the reply answers the last.
    pub messages: Vec<ReplyThreadMessage>,
}

/// One message as the writer reads it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReplyContextMessage {
    /// Whether the person wrote it.
    pub from_owner: bool,
    /// The sender's display name.
    pub from_name: Option<String>,
    /// The day it was written.
    pub written_on: NaiveDate,
    /// Its own words, without quoted history.
    pub text: String,
}

/// Optional guidance supplied by the person in the inline composer.
#[derive(Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct DraftReplyInput {
    /// What the reply should say; empty lets the model decide.
    pub instruction: Option<String>,
    /// The current composer text to rewrite, including unsaved edits. When
    /// present, generation returns text for the composer without saving a draft.
    pub current_draft: Option<String>,
}

impl DraftReplyInput {
    /// Reject oversized input instead of silently discarding the person's words.
    pub fn validate(&self) -> Result<(), DraftReplyError> {
        if self
            .instruction
            .as_ref()
            .is_some_and(|s| s.chars().count() > 4_000)
            || self
                .current_draft
                .as_ref()
                .is_some_and(|s| s.chars().count() > 40_000)
        {
            return Err(DraftReplyError::InvalidInput);
        }
        Ok(())
    }
}

/// What the writer is asked to answer.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReplyRequest {
    /// The thread, for metering.
    pub thread_id: Uuid,
    /// Its subject.
    pub subject: Option<String>,
    /// Its newest messages, oldest first.
    pub messages: Vec<ReplyContextMessage>,
    /// The model the person chose; absent for the free model.
    pub model: Option<DraftModelId>,
    /// Who asked.
    pub trigger: DraftReplyTrigger,
    /// Optional instructions and current composer text.
    #[serde(flatten)]
    pub input: DraftReplyInput,
}

/// A written reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenReply {
    /// The plain-text body.
    pub text: String,
    /// The model that wrote it.
    pub model: String,
}

/// Why the writer wrote nothing; its name is the draft's recorded outcome.
#[derive(Debug, thiserror::Error, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum ReplyWriteError {
    /// AI billing refused a billed draft; `code` is its public denial code.
    #[error("{message}")]
    UsageLimit {
        /// The billing denial code.
        code: String,
        /// Its message.
        message: String,
    },
    /// AI billing couldn't be asked.
    #[error("AI usage validation is temporarily unavailable")]
    BillingUnavailable,
    /// The model wrote nothing usable.
    #[error("the model wrote no reply")]
    Refused,
    /// The writer didn't answer in time.
    #[error("the reply took too long")]
    Timeout,
    /// The model behind the writer failed.
    #[error(transparent)]
    Upstream(UpstreamError),
    /// The writer failed.
    #[error("the reply could not be written")]
    Failed(Report),
}

/// Writes reply text, metered against the thread's owner.
pub trait ReplyWriter: Send + Sync + 'static {
    /// Write the reply `owner` would send.
    fn write(
        &self,
        owner: &MacroUserIdStr<'static>,
        request: &ReplyRequest,
    ) -> impl Future<Output = Result<WrittenReply, ReplyWriteError>> + Send;
}

/// A reply draft to save for a person, recorded as Macro's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacroReplyDraft {
    /// The inbox it is saved in.
    pub link_id: Uuid,
    /// The message it answers.
    pub replying_to_id: Uuid,
    /// Its subject.
    pub subject: String,
    /// Its To recipients.
    pub to: Vec<ReplyAddress>,
    /// Its Cc recipients.
    pub cc: Vec<ReplyAddress>,
    /// Its plain-text body.
    pub body_text: String,
    /// Its HTML body.
    pub body_html: String,
    /// Who asked for it.
    pub trigger: DraftReplyTrigger,
    /// The model that wrote it.
    pub model: String,
}

/// A saved reply draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedReplyDraft {
    /// The draft.
    pub draft_id: Uuid,
    /// Its thread.
    pub thread_id: Uuid,
}

/// Why a reply draft wasn't saved.
#[derive(Debug, thiserror::Error)]
pub enum SaveReplyDraftError {
    /// The message already has an unsent reply draft, kept as it is.
    #[error("the message already has a reply draft")]
    DraftExists(Uuid),
    /// A draft written ahead of time found the person's own draft in the
    /// thread.
    #[error("the thread has an unsent draft")]
    ThreadHasDraft,
    /// The save failed.
    #[error("the reply draft could not be saved")]
    Internal(Report),
}

/// Saves a reply draft only when the message has none, with the record that
/// Macro wrote it, in one transaction.
pub trait ReplyDraftSaver: Send + Sync + 'static {
    /// Save `draft` in `owner`'s inbox.
    fn save_reply_draft(
        &self,
        owner: &MacroUserIdStr<'static>,
        draft: MacroReplyDraft,
    ) -> impl Future<Output = Result<SavedReplyDraft, SaveReplyDraftError>> + Send;
}

impl<T: ReplyDraftSaver> ReplyDraftSaver for std::sync::Arc<T> {
    fn save_reply_draft(
        &self,
        owner: &MacroUserIdStr<'static>,
        draft: MacroReplyDraft,
    ) -> impl Future<Output = Result<SavedReplyDraft, SaveReplyDraftError>> + Send {
        T::save_reply_draft(self, owner, draft)
    }
}

/// What the repository records with a reply draft Macro wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacroDraftOrigin {
    /// The message it answers.
    pub replying_to_id: Uuid,
    /// The person it was written for.
    pub user_id: String,
    /// Who asked for it.
    pub trigger: DraftReplyTrigger,
    /// The model that wrote it.
    pub model: String,
}

/// What a create-only reply draft insert did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacroDraftInsert {
    /// The draft and its origin were stored.
    Inserted(crate::models::SettledDraftIds),
    /// The message already had an unsent reply draft; nothing was written.
    Existing(Uuid),
    /// A draft written ahead of time found another unsent draft in the
    /// thread; nothing was written.
    ThreadHasDraft,
    /// An owner or sent guard refused the write; nothing was written.
    Rejected,
}

/// Draft reply storage.
pub trait DraftReplyStore: Send + Sync + 'static {
    /// The person's settings; defaults when they never saved any.
    fn settings(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<DraftReplySettings, Report>> + Send;
    /// Replace the person's settings.
    fn save_settings(
        &self,
        user: &MacroUserIdStr<'_>,
        settings: &DraftReplySettings,
    ) -> impl Future<Output = Result<(), Report>> + Send;
    /// The thread with its newest [`CONTEXT_MESSAGES`] messages, when it is
    /// in one of the person's own inboxes (direct or attached via
    /// `macro_user_links`), never shared with them.
    fn owned_thread(
        &self,
        user: &MacroUserIdStr<'_>,
        thread_id: Uuid,
    ) -> impl Future<Output = Result<Option<ReplyThread>, Report>> + Send;
    /// Claim the replied-to message for one write, before the model runs,
    /// unless it already has a reply draft (or a reply of Macro's on its way
    /// out), another write for it started within [`WRITE_CLAIM_SECONDS`], or,
    /// ahead of time, the person's writes in the day before `now` reached
    /// [`AHEAD_DRAFTS_PER_DAY`]. A draft of Macro's that was discarded no
    /// longer counts. The claim is kept after its draft goes, so the cap
    /// counts it.
    fn claim_write(
        &self,
        user: &MacroUserIdStr<'_>,
        claim: WriteClaim,
    ) -> impl Future<Output = Result<ClaimedWrite, Report>> + Send;
    /// End a claimed write, whether or not it saved a draft.
    fn finish_write(&self, write_id: Uuid) -> impl Future<Output = Result<(), Report>> + Send;
    /// The reply drafts Macro wrote in one of the person's threads.
    fn origins(
        &self,
        user: &MacroUserIdStr<'_>,
        thread_id: Uuid,
    ) -> impl Future<Output = Result<Vec<DraftReplyOrigin>, Report>> + Send;
}

/// A write about to start: the message it answers, in which inbox, for whom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteClaim {
    /// The inbox.
    pub link_id: Uuid,
    /// The message the draft answers.
    pub replying_to_id: Uuid,
    /// Who asked.
    pub trigger: DraftReplyTrigger,
    /// When it starts.
    pub now: DateTime<Utc>,
}

/// What claiming a message for a write found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimedWrite {
    /// The message is this write's until it finishes.
    Claimed(Uuid),
    /// The message has a reply draft, or another write for it is running and
    /// has none yet.
    Existing(Option<Uuid>),
    /// Ahead of time, the day's [`AHEAD_DRAFTS_PER_DAY`] were written.
    DailyCap,
}

/// Whether Draft reply is on for a person (`enable-email-draft-reply`).
pub trait DraftReplyRollout: Send + Sync + 'static {
    /// Whether it is on; an unreadable flag is off.
    fn enabled(&self, user: &MacroUserIdStr<'_>) -> impl Future<Output = bool> + Send;
}

/// What a draft request did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftReplyOutcome {
    /// A new draft was saved.
    Created(SavedReplyDraft),
    /// Replacement text for the existing composer; nothing was persisted.
    Rewritten(String),
    /// The message already had a reply draft, kept as it is, or another
    /// request is writing one.
    Existing {
        /// The draft, once there is one.
        draft_id: Option<Uuid>,
    },
    /// Nothing was written for a request made ahead of time.
    Skipped(SkipReason),
}

/// Why a draft ahead of time wasn't written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum SkipReason {
    /// The person didn't turn ahead-of-time drafts on.
    AheadOff,
    /// The day's [`AHEAD_DRAFTS_PER_DAY`] were written.
    DailyCap,
    /// The thread has an unsent draft.
    ThreadHasDraft,
}

/// Why a request failed.
#[derive(Debug, thiserror::Error)]
pub enum DraftReplyError {
    /// Guidance exceeded the request limits.
    #[error("draft instructions or current text are too long")]
    InvalidInput,
    /// Draft reply is off for the person.
    #[error("draft reply is not available")]
    Disabled,
    /// The thread isn't in one of the person's own inboxes.
    #[error("thread not found")]
    ThreadNotFound,
    /// The thread has no message to reply to.
    #[error("the thread has no message to reply to")]
    NothingToReply,
    /// AI billing refused a billed draft.
    #[error("{message}")]
    UsageLimit {
        /// The billing denial code.
        code: String,
        /// Its message.
        message: String,
    },
    /// AI billing couldn't be asked.
    #[error("AI usage validation is temporarily unavailable")]
    BillingUnavailable,
    /// The model wrote nothing usable.
    #[error("the model wrote no reply")]
    Refused,
    /// The writer didn't answer in time.
    #[error("the reply took too long")]
    Timeout,
    /// The model behind the writer failed.
    #[error(transparent)]
    Upstream(UpstreamError),
    /// Storage or the writer failed.
    #[error("internal error")]
    Internal(Report),
}

impl From<ReplyWriteError> for DraftReplyError {
    fn from(error: ReplyWriteError) -> Self {
        match error {
            ReplyWriteError::UsageLimit { code, message } => Self::UsageLimit { code, message },
            ReplyWriteError::BillingUnavailable => Self::BillingUnavailable,
            ReplyWriteError::Refused => Self::Refused,
            ReplyWriteError::Timeout => Self::Timeout,
            ReplyWriteError::Upstream(error) => Self::Upstream(error),
            ReplyWriteError::Failed(report) => Self::Internal(report),
        }
    }
}

/// The Draft reply use cases.
pub struct DraftReplyService<S, W, D, R> {
    store: S,
    writer: W,
    saver: D,
    rollout: R,
}

impl<S, W, D, R> DraftReplyService<S, W, D, R>
where
    S: DraftReplyStore,
    W: ReplyWriter,
    D: ReplyDraftSaver,
    R: DraftReplyRollout,
{
    /// Compose the use cases from their ports.
    pub fn new(store: S, writer: W, saver: D, rollout: R) -> Self {
        Self {
            store,
            writer,
            saver,
            rollout,
        }
    }

    /// Write and save a reply draft to the latest message of `user`'s thread.
    #[tracing::instrument(
        name = "email.draft_reply",
        skip_all,
        err,
        fields(
            thread_id = %thread_id,
            trigger = <&str>::from(trigger),
            link_id = Empty,
            outcome = Empty,
            gen_ai.request.model = Empty,
        )
    )]
    pub async fn draft(
        &self,
        user: MacroUserIdStr<'static>,
        thread_id: Uuid,
        trigger: DraftReplyTrigger,
        now: DateTime<Utc>,
        input: DraftReplyInput,
    ) -> Result<DraftReplyOutcome, DraftReplyError> {
        self.require_rollout(&user).await?;
        input.validate()?;
        let span = tracing::Span::current();
        let settings = self
            .store
            .settings(&user)
            .await
            .map_err(DraftReplyError::Internal)?;
        if trigger == DraftReplyTrigger::Ahead && !settings.ahead_enabled {
            return Ok(skipped(&span, SkipReason::AheadOff));
        }
        let thread = self
            .store
            .owned_thread(&user, thread_id)
            .await
            .map_err(DraftReplyError::Internal)?
            .ok_or(DraftReplyError::ThreadNotFound)?;
        span.record("link_id", tracing::field::display(thread.link_id));
        let latest = thread
            .messages
            .last()
            .ok_or(DraftReplyError::NothingToReply)?;
        if input.current_draft.is_some() && trigger == DraftReplyTrigger::Click {
            let written = self
                .writer
                .write(
                    &user,
                    &ReplyRequest {
                        thread_id,
                        subject: thread.subject.as_deref().map(|s| truncate(s, LINE_CHARS)),
                        messages: context_messages(&thread),
                        model: settings.click_model,
                        trigger,
                        input,
                    },
                )
                .await?;
            span.record("outcome", "rewritten");
            return Ok(DraftReplyOutcome::Rewritten(written.text));
        }
        // Any draft in the thread is the person's work in progress.
        if trigger == DraftReplyTrigger::Ahead && thread.has_unsent_draft {
            return Ok(skipped(&span, SkipReason::ThreadHasDraft));
        }

        let claim = WriteClaim {
            link_id: thread.link_id,
            replying_to_id: latest.id,
            trigger,
            now,
        };
        let write_id = match self
            .store
            .claim_write(&user, claim)
            .await
            .map_err(DraftReplyError::Internal)?
        {
            ClaimedWrite::Claimed(write_id) => write_id,
            ClaimedWrite::Existing(draft_id) => {
                span.record("outcome", "existing");
                return Ok(DraftReplyOutcome::Existing { draft_id });
            }
            ClaimedWrite::DailyCap => return Ok(skipped(&span, SkipReason::DailyCap)),
        };
        let model = match trigger {
            DraftReplyTrigger::Click => settings.click_model,
            DraftReplyTrigger::Ahead => settings.ahead_model,
        };
        let outcome = self
            .write_and_save(&user, &thread, latest.id, trigger, model, input)
            .await;
        if let Err(report) = self.store.finish_write(write_id).await {
            // The claim lapses after WRITE_CLAIM_SECONDS instead.
            tracing::warn!(error = ?report, "draft reply claim not released");
        }
        outcome
    }

    /// Write the reply to `replying_to_id` and save it, under the caller's
    /// claim on that message.
    async fn write_and_save(
        &self,
        user: &MacroUserIdStr<'static>,
        thread: &ReplyThread,
        replying_to_id: Uuid,
        trigger: DraftReplyTrigger,
        model: Option<DraftModelId>,
        input: DraftReplyInput,
    ) -> Result<DraftReplyOutcome, DraftReplyError> {
        let span = tracing::Span::current();
        let request = ReplyRequest {
            thread_id: thread.thread_id,
            subject: thread.subject.as_deref().map(|s| truncate(s, LINE_CHARS)),
            messages: context_messages(thread),
            model,
            trigger,
            input,
        };
        let written = self
            .writer
            .write(user, &request)
            .await
            .inspect_err(|error| {
                span.record("outcome", <&str>::from(error));
            })?;
        span.record("gen_ai.request.model", written.model.as_str());

        let (to, cc) = reply_recipients(thread);
        let draft = MacroReplyDraft {
            link_id: thread.link_id,
            replying_to_id,
            subject: reply_subject(thread.subject.as_deref()),
            to,
            cc,
            body_html: reply_html(&written.text),
            body_text: written.text,
            trigger,
            model: written.model,
        };
        match self.saver.save_reply_draft(user, draft).await {
            Ok(saved) => {
                span.record("outcome", "created");
                Ok(DraftReplyOutcome::Created(saved))
            }
            // A draft the person saved while the model wrote wins; the new
            // text is dropped.
            Err(SaveReplyDraftError::DraftExists(draft_id)) => {
                span.record("outcome", "existing");
                Ok(DraftReplyOutcome::Existing {
                    draft_id: Some(draft_id),
                })
            }
            Err(SaveReplyDraftError::ThreadHasDraft) => {
                Ok(skipped(&span, SkipReason::ThreadHasDraft))
            }
            Err(SaveReplyDraftError::Internal(report)) => Err(DraftReplyError::Internal(report)),
        }
    }

    /// The person's settings.
    pub async fn settings(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<DraftReplySettings, DraftReplyError> {
        self.require_rollout(user).await?;
        self.store
            .settings(user)
            .await
            .map_err(DraftReplyError::Internal)
    }

    /// Replace the person's settings.
    pub async fn save_settings(
        &self,
        user: &MacroUserIdStr<'static>,
        settings: DraftReplySettings,
    ) -> Result<DraftReplySettings, DraftReplyError> {
        self.require_rollout(user).await?;
        self.store
            .save_settings(user, &settings)
            .await
            .map_err(DraftReplyError::Internal)?;
        Ok(settings)
    }

    /// The reply drafts Macro wrote in one of the person's threads.
    pub async fn origins(
        &self,
        user: &MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> Result<Vec<DraftReplyOrigin>, DraftReplyError> {
        self.require_rollout(user).await?;
        self.store
            .origins(user, thread_id)
            .await
            .map_err(DraftReplyError::Internal)
    }

    async fn require_rollout(&self, user: &MacroUserIdStr<'static>) -> Result<(), DraftReplyError> {
        if self.rollout.enabled(user).await {
            Ok(())
        } else {
            Err(DraftReplyError::Disabled)
        }
    }
}

/// Record why nothing was written and say so.
fn skipped(span: &tracing::Span, reason: SkipReason) -> DraftReplyOutcome {
    span.record("outcome", <&str>::from(reason));
    DraftReplyOutcome::Skipped(reason)
}

/// The thread's messages as the writer reads them: each one's own words,
/// without quoted history, bounded.
pub(crate) fn context_messages(thread: &ReplyThread) -> Vec<ReplyContextMessage> {
    let skip = thread.messages.len().saturating_sub(CONTEXT_MESSAGES);
    thread
        .messages
        .iter()
        .skip(skip)
        .map(|message| ReplyContextMessage {
            from_owner: message.from_owner,
            from_name: message
                .from
                .as_ref()
                .and_then(|from| from.name.as_deref())
                .map(|name| truncate(name, LINE_CHARS)),
            written_on: message.written_at.date_naive(),
            text: truncate(&crate::focus::new_text(&message.text), MESSAGE_CHARS),
        })
        .collect()
}

/// Reply all to the latest message: its sender, copying everyone else it
/// went to. When the person sent it, a follow-up to the same people.
pub(crate) fn reply_recipients(thread: &ReplyThread) -> (Vec<ReplyAddress>, Vec<ReplyAddress>) {
    let Some(latest) = thread.messages.last() else {
        return (Vec::new(), Vec::new());
    };
    if latest.from_owner {
        return (latest.to.clone(), latest.cc.clone());
    }
    let to: Vec<ReplyAddress> = latest.from.iter().cloned().collect();
    let mut seen: Vec<String> = to
        .iter()
        .map(|address| address.email.to_lowercase())
        .chain(std::iter::once(thread.owner_email.to_lowercase()))
        .collect();
    let mut cc = Vec::new();
    for address in latest.to.iter().chain(&latest.cc) {
        let email = address.email.to_lowercase();
        if !seen.contains(&email) {
            seen.push(email);
            cc.push(address.clone());
        }
    }
    (to, cc)
}

/// The subject with one `Re:` in front.
pub(crate) fn reply_subject(subject: Option<&str>) -> String {
    let subject = subject.unwrap_or_default().trim();
    let replied = subject
        .get(..3)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("re:"));
    if replied {
        subject.to_owned()
    } else {
        format!("Re: {subject}")
    }
}

/// Plain text as HTML: a paragraph per blank-line-separated block, its lines
/// broken where the text breaks them.
pub(crate) fn reply_html(text: &str) -> String {
    text.split("\n\n")
        .map(str::trim)
        .filter(|paragraph| !paragraph.is_empty())
        .map(|paragraph| {
            let lines: Vec<String> = paragraph
                .lines()
                .map(|line| html_escape::encode_text(line.trim_end()).into_owned())
                .collect();
            format!("<p>{}</p>", lines.join("<br>"))
        })
        .collect()
}

fn truncate(text: &str, limit: usize) -> String {
    text.trim().chars().take(limit).collect()
}
