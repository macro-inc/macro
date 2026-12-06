//! What routine suggestions need from outside: storage, what the person's
//! accounts hold, and the hidden agent sessions that suggest.

use std::future::Future;

use anyhow::Result;
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use routine_program::Surface;
use serde::Serialize;

use suggestions::domain::model::{GenerationTrigger, RoutineText};

use super::mine::{EmailTask, MailboxMessage, Mined};
use super::model::{
    CheckedSuggestion, GenerationStatus, RetireSuggestion, RoutineGenerationReport,
    RoutineSuggestions, StoredSuggestion, SuggestOutcome, SuggestRequest, SuggestionReview,
};
use super::state::Transition;
use super::work::WorkList;
use crate::domain::models::ActionConfiguration;

/// Which part of the work a routines session does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BriefPart<'a> {
    /// Catalog picks and drafts, in one session.
    Whole,
    /// Catalog picks only; another session drafts.
    Picks,
    /// Drafts only; another session picks. From the streams of work found in
    /// their month of mail, or from their newest mail alone when none were
    /// found.
    Drafts(Option<&'a WorkList>),
}

impl BriefPart<'_> {
    /// Its name on spans.
    pub fn name(self) -> &'static str {
        match self {
            Self::Whole => "whole",
            Self::Picks => "picks",
            Self::Drafts(_) => "drafts",
        }
    }

    /// Whether its brief carries the list of work found in the month's mail,
    /// which the session holds and its traces record none of.
    pub fn carries_work_list(self) -> bool {
        matches!(self, Self::Drafts(Some(_)))
    }
}

/// The model call that finds a person's work in their mail, recorded with a
/// generation session's usage and never billed. Object-safe
/// (`async_trait`): the service holds it erased.
#[async_trait::async_trait]
pub trait WorkModel: Send + Sync + 'static {
    /// `model`'s answer to `prompt` in the shape of `schema`, for
    /// `user`, recorded with session `session`.
    async fn complete(
        &self,
        user: &MacroUserIdStr<'static>,
        session: Uuid,
        model: &str,
        prompt: String,
        schema: serde_json::Value,
    ) -> Result<serde_json::Value>;
}

/// What AI suggested for each person, and what became of it.
pub trait SuggestionRepo: Send + Sync + 'static {
    /// How many suggestions session `session` handed back and kept.
    fn kept_by(
        &self,
        user: &MacroUserIdStr<'_>,
        session: Uuid,
    ) -> impl Future<Output = Result<u32>> + Send;

    /// Keep `suggestion`, handed back by `session` of `generation` for the
    /// person, with its card when it has one, and log both; its id, or why
    /// not, keeping nothing. Under the person's suggestion lock, so two
    /// concurrent sessions can't pass a limit or keep one catalog routine
    /// twice: the session's [`MAX_KEPT_PER_SESSION`], a catalog pick the
    /// person has open, dismissed or saved (or dismissed as a template), and
    /// the feed's limits for a card.
    ///
    /// [`MAX_KEPT_PER_SESSION`]: super::MAX_KEPT_PER_SESSION
    fn add(
        &self,
        user: &MacroUserIdStr<'_>,
        session: Uuid,
        generation: Uuid,
        suggestion: &CheckedSuggestion,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Kept>> + Send;

    /// Retire the person's suggestion `id` and its card for `reason`, logged
    /// as `session` of `generation`'s, as [`RoutineSuggestionState::on`]
    /// allows; whether it moved (only an open one does).
    ///
    /// [`RoutineSuggestionState::on`]: super::state::RoutineSuggestionState::on
    fn retire(
        &self,
        user: &MacroUserIdStr<'_>,
        id: Uuid,
        session: Uuid,
        generation: Uuid,
        reason: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Every suggestion AI made for the person, dismissed and retired ones
    /// too.
    fn suggestions(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<StoredSuggestion>>> + Send;

    /// Catalog routines the person dismissed as Macro's templates, by key.
    fn dismissed_templates(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<String>>> + Send;

    /// Dismiss the person's suggestion `id` and its card for good, as
    /// [`RoutineSuggestionState::on`] allows; what that did, or none when it
    /// isn't theirs.
    ///
    /// [`RoutineSuggestionState::on`]: super::state::RoutineSuggestionState::on
    fn dismiss(
        &self,
        user: &MacroUserIdStr<'_>,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<Transition>>> + Send;

    /// Dismiss catalog routine `key` as a template for the person, for good.
    fn dismiss_template(
        &self,
        user: &MacroUserIdStr<'_>,
        key: &str,
    ) -> impl Future<Output = Result<()>> + Send;

    /// The suggestions the person's routines were saved from.
    fn saved_from(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<Uuid>>> + Send;

    /// The routines AI drafted in the person's suggestions `ids`, by
    /// suggestion; catalog picks and suggestions not theirs are left out.
    fn drafted(
        &self,
        user: &MacroUserIdStr<'_>,
        ids: &[Uuid],
    ) -> impl Future<Output = Result<Vec<(Uuid, ActionConfiguration)>>> + Send;
}

/// One of the newest messages in an inbox, read from the provider.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InboxMessage {
    /// The sender, as `Name <address>` or the address alone.
    pub from: Option<String>,
    /// The recipients, likewise.
    pub to: Vec<String>,
    pub subject: Option<String>,
    /// The provider's labels or folders.
    pub labels: Vec<String>,
    /// The provider's short preview of the body.
    pub snippet: Option<String>,
    pub received_at: Option<DateTime<Utc>>,
}

/// What the person's accounts hold, read when suggestions are generated.
pub trait SuggestionSources: Send + Sync + 'static {
    /// Up to `limit` of the newest messages across the person's own
    /// inboxes, newest first, read from the provider so it works before
    /// their mail has synchronized.
    fn inbox(
        &self,
        user: &MacroUserIdStr<'static>,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<InboxMessage>>> + Send;

    /// The person's mail of the last `days` days across their own inboxes,
    /// newest first: up to `limit` messages, with text (the snippet) only on
    /// the newest `texts`. Read from the provider, like [`Self::inbox`].
    fn inbox_window(
        &self,
        user: &MacroUserIdStr<'static>,
        days: u16,
        limit: u16,
        texts: u16,
    ) -> impl Future<Output = Result<Vec<InboxMessage>>> + Send;

    /// What the person sent in the last `days` days from their own
    /// accounts, newest first, read like [`Self::inbox_window`].
    fn sent_window(
        &self,
        user: &MacroUserIdStr<'static>,
        days: u16,
        limit: u16,
        texts: u16,
    ) -> impl Future<Output = Result<Vec<InboxMessage>>> + Send;

    /// The person's mail of the last `days` days across their own
    /// accounts, received, sent and archived (no drafts, spam or trash),
    /// newest first: up to `limit` messages, without their text, with the
    /// labels on each. Read from the provider, like [`Self::inbox`].
    fn month(
        &self,
        user: &MacroUserIdStr<'static>,
        days: u16,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<MailboxMessage>>> + Send;

    /// The tasks the person made from an email thread in the last `days`
    /// days, newest first.
    fn email_tasks(
        &self,
        user: &MacroUserIdStr<'static>,
        days: u16,
    ) -> impl Future<Output = Result<Vec<EmailTask>>> + Send;

    /// The apps the person connected for tool use, by slug.
    fn apps(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<String>>> + Send;

    /// Whether the person may add companies to a team's CRM: they are in a
    /// team, and its CRM is open to them.
    fn crm(&self, user: &MacroUserIdStr<'static>) -> impl Future<Output = Result<bool>> + Send;
}

/// Routine suggestions as the API serves them.
pub trait RoutineSuggestionApi: Send + Sync + 'static {
    /// The person's suggestions: AI's, then Macro's templates filling each
    /// surface (only `surface`, when given). Reading never generates.
    fn suggestions(
        &self,
        user: &MacroUserIdStr<'static>,
        surface: Option<Surface>,
    ) -> impl Future<Output = Result<RoutineSuggestions>> + Send;

    /// What a routines session suggesting for `surfaces`, of a generation
    /// started by `trigger`, is told for its `part` of the work: the
    /// person's newest mail and apps as untrusted data, the catalog, and
    /// what they dismissed.
    fn brief(
        &self,
        user: &MacroUserIdStr<'static>,
        surfaces: &[Surface],
        trigger: GenerationTrigger,
        timezone: chrono_tz::Tz,
        part: BriefPart<'_>,
    ) -> impl Future<Output = Result<String>> + Send;

    /// The streams of work in the person's last month of mail, found in one
    /// model call recorded with routines session `session`'s usage. Hidden:
    /// stored nowhere.
    fn find_work(
        &self,
        user: &MacroUserIdStr<'static>,
        session: Uuid,
    ) -> impl Future<Output = Result<WorkList>> + Send;

    /// Draw Email routines from what the person did to their last month of
    /// mail, replay each over it, and keep, switched off, the ones that
    /// agree with them often enough, as routines session `session` of
    /// generation `generation` (one no agent runs in). No model call.
    /// For the generation that runs it, never a request.
    fn mine(
        &self,
        user: &MacroUserIdStr<'static>,
        session: Uuid,
        generation: Uuid,
    ) -> impl Future<Output = Result<Mined>> + Send;

    /// How the person's suggestions `ids` that drafted a routine read on
    /// their cards in the Suggestions feed, with one-off times in
    /// `timezone`; the rest are left out. For the feed, which checked its
    /// own flag.
    fn texts(
        &self,
        user: &MacroUserIdStr<'static>,
        ids: &[Uuid],
        timezone: chrono_tz::Tz,
    ) -> impl Future<Output = Result<Vec<(Uuid, RoutineText)>>> + Send;

    /// How many routine suggestions the person's routines session `session`
    /// suggested and kept; retirements don't count.
    fn suggested(
        &self,
        user: &MacroUserIdStr<'static>,
        session: Uuid,
    ) -> impl Future<Output = Result<u32>> + Send;

    /// Log what a generation's routines sessions did for the person: one
    /// `routine_suggestions.generated` event and one
    /// `routine_suggestions.surface` per surface, the dashboard's contract.
    fn record(
        &self,
        user: &MacroUserIdStr<'static>,
        report: RoutineGenerationReport,
    ) -> impl Future<Output = ()> + Send;

    /// Every suggestion AI made for the person, for the routines session
    /// the request `correlation` names.
    fn review(
        &self,
        principal: &model_owner::CreationPrincipal,
        correlation: Option<Uuid>,
    ) -> impl Future<Output = Result<SuggestionReview>> + Send;

    /// Retire an open suggestion that no longer fits, from a routines
    /// session.
    fn retire(
        &self,
        principal: &model_owner::CreationPrincipal,
        correlation: Option<Uuid>,
        id: Uuid,
        request: RetireSuggestion,
    ) -> impl Future<Output = Result<SuggestOutcome>> + Send;

    /// The person isn't interested in suggestion `id`, AI's or a template:
    /// it is never suggested again.
    fn dismiss(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Keep a suggestion a routines session hands back, from the request
    /// `correlation` names (its code-mode invocation), after checking it.
    /// Only the person's own open routines sessions may suggest.
    fn suggest(
        &self,
        principal: &model_owner::CreationPrincipal,
        correlation: Option<Uuid>,
        request: SuggestRequest,
    ) -> impl Future<Output = Result<SuggestOutcome>> + Send;
}

/// Where the person's latest generation is, as the generations' owner
/// records it. Object-safe, so the harness hands in one adapter.
#[async_trait::async_trait]
pub trait GenerationStatuses: Send + Sync + 'static {
    /// The status of the person's latest generation; none when they never
    /// had one.
    async fn latest(&self, user: &MacroUserIdStr<'_>) -> Result<Option<GenerationStatus>>;
}

/// What keeping a suggestion did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// Stored, with this id.
    Stored(Uuid),
    /// The session kept the most it may.
    SessionFull,
    /// The person has this catalog routine open, dismissed or saved already.
    Taken,
    /// Its routine suggestion would pass the person's open suggestions limit.
    SuggestionsFull,
    /// Its routine suggestion would pass the generation's new suggestions limit.
    NightFull,
}
