//! Routine suggestions: routines AI suggests for one person, and Macro's
//! catalog routines filling in.
//!
//! Hidden routines sessions of the person's generations (onboarding and
//! nightly, run by the `suggestion_generation` crate, which also runs their
//! suggestions sessions) are told what [`RoutineSuggestionApi::brief`] says: the
//! person's newest mail and connected apps as untrusted data, Macro's
//! catalog, and what they dismissed. At onboarding, behind
//! [`ROUTINE_FIND_WORK_FLAG`], one session picks from the catalog at once
//! while [`RoutineSuggestionApi::find_work`] lists the streams of work in the
//! person's last month of mail ([`work`]), and a second drafts from that
//! list. Each hands back suggestions through
//! `macro.routines.suggest` ([`RoutineSuggestionApi::suggest`]), which only the
//! person's own open routines sessions may call. A suggestion is a catalog
//! routine with bounded knob values, or a routine the session drafted that
//! passes saving's checks; [`decode`] is the boundary. A nightly session also
//! reads what it suggested before (`macro.routines.review`) and retires what
//! no longer fits (`macro.routines.retire`); suggestions are never rewritten.
//! Every kept and retired suggestion is logged in `suggestion_change`.
//!
//! A read serves, per surface, AI's open suggestions best first, then
//! catalog routines marked `suggest` as Macro's templates, to
//! [`PER_SURFACE`] (drafted routines to [`DRAFTED_PER_SURFACE`] with
//! [`ROUTINE_FIND_WORK_FLAG`] on), skipping what the person dismissed or saved
//! a routine from. Dismissal is permanent and later generations are told.
//!
//! An AI suggestion's state is stored; [`state::RoutineSuggestionState::on`]
//! is the one function that changes it and its card in the Suggestions feed
//! (retiring, dismissing, saving).

pub mod decode;
pub mod mine;
pub mod model;
pub mod ports;
pub mod prompt;
pub mod state;
pub mod text;
pub mod work;

use std::collections::HashSet;
use std::sync::Arc;

use anyhow::{Result, bail};
use chrono::Utc;
use chrono_tz::Tz;
use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use model_owner::CreationPrincipal;
use routine_program::{CATALOG, Surface};
use suggestions_core::model::{GenerationSession, GenerationTrigger, RoutineText, SessionKind};
use suggestions_core::ports::GenerationSessions;
use tracing::Instrument as _;

use self::model::{
    CheckedSuggestion, GenerationStatus, RetireSuggestion, ReviewedSuggestion,
    RoutineGenerationReport, RoutineSuggestion, RoutineSuggestions, StoredPick, StoredSuggestion,
    SuggestOutcome, SuggestRequest, SuggestedPick, SuggestionFrom, SuggestionReview,
};
use suggestions_core::service::{NEW_PER_GENERATION, OPEN_LIMIT};

use self::ports::{
    BriefPart, GenerationStatuses, Kept, SuggestionRepo, SuggestionSources, WorkModel,
};
use self::state::{RoutineSuggestionState, Transition};
use self::work::{
    SENT_MESSAGES, SENT_TEXTS, WORK_DAYS, WORK_MESSAGES, WORK_MODEL, WORK_TEXTS, WORK_TRIES,
    WorkList,
};
use super::event_rollout::EVENT_ROUTINES_FLAG;
use super::models::ActionPolicyError;
use super::ports::{
    RequestSessions, RoutineCode, ScheduledActionService, SuggestionOrigin, SuggestionOrigins,
};

#[cfg(test)]
mod test;

/// The PostHog flag that turns routine suggestions on for a person.
pub const ROUTINE_SUGGESTIONS_FLAG: &str = "enable-routine-suggestions";
/// The PostHog flag that has a person's onboarding find the work in their
/// last month of mail, and draft routines from it in a session of its own.
pub const ROUTINE_FIND_WORK_FLAG: &str = "routine-suggestions-find-work";
/// Inbox messages a brief holds.
pub const INBOX_MESSAGES: u16 = 100;
/// Suggestions shown per surface: AI's, then Macro's templates.
pub const PER_SURFACE: usize = 3;
/// Most drafted routines a surface shows with [`ROUTINE_FIND_WORK_FLAG`] on,
/// where drafting from the month's streams makes more than [`PER_SURFACE`]
/// worth showing. Catalog picks and templates still stop at [`PER_SURFACE`].
pub const DRAFTED_PER_SURFACE: usize = 8;
/// AI's catalog picks onboarding shows switched on, at most.
pub const MAX_ON_BY_DEFAULT: usize = 2;
/// The keep estimate a catalog pick needs to be shown switched on.
pub const ON_BY_DEFAULT_KEEP: f32 = 0.6;
/// Suggestions one session may keep.
pub const MAX_KEPT_PER_SESSION: u32 = 12;
/// The most messages of a person's month of mail routines are drawn from:
/// what email_service reads in one window.
pub const MINE_MESSAGES: u16 = 500;
/// Names Macro's templates' ids, per person and catalog key.
const TEMPLATE_NAMESPACE: Uuid = Uuid::from_u128(0x7c1f_0b5e_3d2a_4e9b_9a41_5f6c_2d8e_a017);

/// What routines sessions are told to write routines with.
#[derive(Debug, Clone)]
pub struct RoutineBriefing {
    /// The SDK's routines guide, as drafts read it.
    pub guide: &'static str,
    /// The model the Ask AI steps they write run on.
    pub agent_model: String,
    /// Whether this deployment evaluates trigger conditions, which a
    /// routine started on mail is drafted with.
    pub conditions: bool,
}

pub(crate) const ALL_SURFACES: [Surface; 9] = [
    Surface::Email,
    Surface::Calendar,
    Surface::Tasks,
    Surface::Files,
    Surface::Crm,
    Surface::Chat,
    Surface::Calls,
    Surface::Reviews,
    Surface::Agents,
];

/// The id of catalog routine `key` as Macro's template for `user`: the
/// same on every read, so it can be dismissed and saved from.
pub fn template_id(user: &MacroUserIdStr<'_>, key: &str) -> Uuid {
    Uuid::new_v5(
        &TEMPLATE_NAMESPACE,
        format!("{}\n{key}", user.as_ref()).as_bytes(),
    )
}

/// Serves routine suggestions and the tools routines sessions write them
/// with.
pub struct RoutineSuggestionService<Actions, Repo, Sources, Code, Flags> {
    actions: Arc<Actions>,
    repo: Arc<Repo>,
    sources: Arc<Sources>,
    code: Arc<Code>,
    request_sessions: Arc<dyn RequestSessions>,
    generation_sessions: Arc<dyn GenerationSessions>,
    statuses: Arc<dyn GenerationStatuses>,
    flags: Option<Flags>,
    briefing: RoutineBriefing,
    /// What finds the work in a person's mail; without it, none is found.
    work: Option<Arc<dyn WorkModel>>,
}

impl<Actions, Repo, Sources, Code, Flags>
    RoutineSuggestionService<Actions, Repo, Sources, Code, Flags>
where
    Actions: ScheduledActionService,
    Repo: SuggestionRepo,
    Sources: SuggestionSources,
    Code: RoutineCode,
    Flags: FeatureFlags + 'static,
{
    /// Without `flags` suggestions are off for everyone.
    #[expect(clippy::too_many_arguments, reason = "each port is its own adapter")]
    pub fn new(
        actions: Arc<Actions>,
        repo: Arc<Repo>,
        sources: Arc<Sources>,
        code: Arc<Code>,
        request_sessions: Arc<dyn RequestSessions>,
        generation_sessions: Arc<dyn GenerationSessions>,
        statuses: Arc<dyn GenerationStatuses>,
        flags: Option<Flags>,
        briefing: RoutineBriefing,
    ) -> Self {
        Self {
            actions,
            repo,
            sources,
            code,
            request_sessions,
            generation_sessions,
            statuses,
            flags,
            briefing,
            work: None,
        }
    }

    /// Find the work in a person's month of mail with `model`.
    pub fn with_work_model(mut self, model: Arc<dyn WorkModel>) -> Self {
        self.work = Some(model);
        self
    }

    /// The flags for the person; none when they can't be read.
    async fn flags(&self, user: &MacroUserIdStr<'_>) -> Option<feature_flags_core::FlagSnapshot> {
        self.flags
            .as_ref()?
            .load(user)
            .await
            .inspect_err(|error| {
                tracing::warn!(
                    ?error,
                    "feature flags unavailable; routine suggestions stay off"
                );
            })
            .ok()
    }

    #[tracing::instrument(name = "routine.suggestions_flag", err, skip_all)]
    async fn require_flag(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> Result<feature_flags_core::FlagSnapshot> {
        match self.flags(user).await {
            Some(flags) if flags.is_enabled(ROUTINE_SUGGESTIONS_FLAG) => Ok(flags),
            _ => bail!(ActionPolicyError::NotFound),
        }
    }

    /// The person's open routines session the request came from.
    async fn session(
        &self,
        principal: &CreationPrincipal,
        correlation: Option<Uuid>,
    ) -> Result<(MacroUserIdStr<'static>, GenerationSession, Vec<Surface>)> {
        let user = principal
            .owner()
            .as_user()
            .ok_or(ActionPolicyError::NotSuggesting)?
            .clone();
        let session = match correlation {
            Some(correlation) => self.request_sessions.session_of(correlation).await?,
            None => None,
        };
        let session = match session {
            Some(session) => self
                .generation_sessions
                .open_session(session)
                .await
                .map_err(|error| {
                    anyhow::anyhow!("could not read a generation session: {error:?}")
                })?,
            None => None,
        };
        let Some(session) =
            session.filter(|session| session.user == user && session.kind == SessionKind::Routines)
        else {
            bail!(ActionPolicyError::NotSuggesting);
        };
        let surfaces = session
            .surfaces
            .iter()
            .map(|name| {
                Ok(serde_json::from_value(serde_json::Value::String(
                    name.clone(),
                ))?)
            })
            .collect::<Result<Vec<Surface>>>()?;
        let span = tracing::Span::current();
        span.record("agent.session.id", session.session.to_string());
        if let Some(trace) = &session.trace_id {
            span.record("suggestion.generation.trace_id", trace.as_str());
        }
        Ok((user, session, surfaces))
    }

    /// The person's suggestions, per surface AI's then Macro's templates.
    /// A surface shows up to `drafted` drafted routines; with `mined_only`,
    /// Email shows only routines drawn from their own mail.
    async fn answer(
        &self,
        user: &MacroUserIdStr<'static>,
        surface: Option<Surface>,
        drafted: usize,
        mined_only: bool,
    ) -> Result<RoutineSuggestions> {
        let (status, stored, dismissed_templates, saved_from) = tokio::try_join!(
            self.statuses.latest(user),
            self.repo.suggestions(user),
            self.repo.dismissed_templates(user),
            self.repo.saved_from(user),
        )?;
        Ok(RoutineSuggestions {
            status: status.unwrap_or(GenerationStatus::None),
            suggestions: fill(
                user,
                &stored,
                &dismissed_templates,
                &saved_from,
                surface,
                drafted,
                mined_only,
            ),
        })
    }

    /// Check and keep one suggestion `session` handed back.
    async fn keep(
        &self,
        principal: &CreationPrincipal,
        user: &MacroUserIdStr<'static>,
        session: &GenerationSession,
        allowed: &[Surface],
        request: SuggestRequest,
    ) -> Result<SuggestOutcome> {
        // Keeping counts again under the person's lock; this only spares a
        // drafted routine's check when the session is done.
        let kept = self.repo.kept_by(user, session.session).await?;
        if kept >= MAX_KEPT_PER_SESSION {
            return Ok(rejected(vec![session_full()]));
        }
        let (checked, check) = match request {
            SuggestRequest::Catalog {
                key,
                knobs,
                reason,
                surfaces,
                keep_probability,
                card,
            } => {
                if card.is_some() {
                    return Ok(rejected(vec![
                        "only a drafted routine is shown among suggestions; leave `card` out of a catalog routine"
                            .to_owned(),
                    ]));
                }
                (
                    decode::catalog_pick(&key, knobs, &reason, surfaces, keep_probability, allowed),
                    None,
                )
            }
            SuggestRequest::Routine {
                routine,
                created,
                reason,
                surfaces,
                keep_probability,
                card,
            } => {
                let check = self
                    .actions
                    .check_action(principal, routine, created, Vec::new(), None)
                    .await?;
                if !check.ok {
                    return Ok(SuggestOutcome {
                        ok: false,
                        problems: check.problems.clone(),
                        check: Some(check),
                        id: None,
                    });
                }
                (
                    decode::drafted_pick(
                        check.routine.clone(),
                        &reason,
                        surfaces,
                        keep_probability,
                        card,
                        allowed,
                    ),
                    Some(check),
                )
            }
        };
        match checked {
            Ok(checked) => {
                let kept = self
                    .repo
                    .add(
                        user,
                        session.session,
                        session.generation,
                        &checked,
                        Utc::now(),
                    )
                    .await?;
                let problem = match kept {
                    Kept::Stored(id) => {
                        return Ok(SuggestOutcome {
                            ok: true,
                            problems: Vec::new(),
                            check,
                            id: Some(id),
                        });
                    }
                    Kept::SessionFull => session_full(),
                    // A retired pick may be suggested again; an open,
                    // dismissed or saved one may not.
                    Kept::Taken => match &checked.pick {
                        StoredPick::Catalog { key, .. } => format!(
                            "`{key}` was suggested already or dismissed; suggest something else"
                        ),
                        StoredPick::Routine { .. } => {
                            "this was suggested already; suggest something else".to_owned()
                        }
                    },
                    Kept::SuggestionsFull => format!(
                        "the user has {OPEN_LIMIT} open suggestions, and a drafted routine is one; \
                         retire a suggestion that matters less first"
                    ),
                    Kept::NightFull => format!(
                        "this generation added {NEW_PER_GENERATION} suggestions, the most for one night, \
                         and a drafted routine is one; stop drafting"
                    ),
                };
                Ok(SuggestOutcome {
                    ok: false,
                    problems: vec![problem],
                    check,
                    id: None,
                })
            }
            Err(problems) => Ok(SuggestOutcome {
                ok: false,
                problems,
                check,
                id: None,
            }),
        }
    }

    /// Catalog keys and routine names the person was suggested or dismissed.
    async fn dismissed_names(&self, user: &MacroUserIdStr<'static>) -> Vec<String> {
        let (stored, templates) = tokio::join!(
            self.repo.suggestions(user),
            self.repo.dismissed_templates(user),
        );
        let mut names = templates.unwrap_or_default();
        names.extend(stored.unwrap_or_default().into_iter().map(
            |suggestion| match suggestion.pick {
                StoredPick::Catalog { key, .. } => key,
                StoredPick::Routine { routine } => routine.name,
            },
        ));
        names
    }
}

impl<Actions, Repo, Sources, Code, Flags> ports::RoutineSuggestionApi
    for RoutineSuggestionService<Actions, Repo, Sources, Code, Flags>
where
    Actions: ScheduledActionService,
    Repo: SuggestionRepo,
    Sources: SuggestionSources,
    Code: RoutineCode,
    Flags: FeatureFlags + 'static,
{
    async fn suggestions(
        &self,
        user: &MacroUserIdStr<'static>,
        surface: Option<Surface>,
    ) -> Result<RoutineSuggestions> {
        let flags = self.require_flag(user).await?;
        // Generations behind this flag draw Email's routines from the
        // person's own mail, so Email shows those or nothing.
        let find_work = flags.is_enabled(ROUTINE_FIND_WORK_FLAG);
        let drafted = if find_work {
            DRAFTED_PER_SURFACE
        } else {
            PER_SURFACE
        };
        self.answer(user, surface, drafted, find_work).await
    }

    #[tracing::instrument(name = "routine.suggestions.brief", skip_all, fields(
        routine.suggestions.surfaces = ?surfaces,
        routine.suggestions.part = part.name(),
        routine.suggestions.work_streams = tracing::field::Empty,
        routine.suggestions.inbox_messages = tracing::field::Empty,
        routine.suggestions.apps = tracing::field::Empty,
        routine.suggestions.code = tracing::field::Empty,
        routine.suggestions.events = tracing::field::Empty,
        routine.suggestions.crm = tracing::field::Empty,
    ), err)]
    async fn brief(
        &self,
        user: &MacroUserIdStr<'static>,
        surfaces: &[Surface],
        trigger: GenerationTrigger,
        timezone: Tz,
        part: BriefPart<'_>,
    ) -> Result<String> {
        // A drafted routine starts on mail through a condition, and saving
        // one needs both conditions and this flag: told otherwise, a session
        // would draft what a check refuses.
        let flags = self.require_flag(user).await?;
        let events = self.briefing.conditions && flags.is_enabled(EVENT_ROUTINES_FLAG);
        let code = self.code.sdk().is_some();
        let (inbox, apps, crm, dismissed) = tokio::join!(
            self.sources.inbox(user, INBOX_MESSAGES),
            self.sources.apps(user),
            self.sources.crm(user),
            self.dismissed_names(user),
        );
        let inbox = inbox
            .inspect_err(|error| tracing::warn!(error = ?error, "could not read the inbox to suggest routines"))
            .unwrap_or_default();
        let apps = apps
            .inspect_err(|error| tracing::warn!(error = ?error, "could not read connected apps to suggest routines"))
            .unwrap_or_default();
        // When it can't be read, no draft is told to add companies: a routine
        // whose CRM tool refuses it would fail every run.
        let crm = crm
            .inspect_err(|error| tracing::warn!(error = ?error, "could not read CRM access to suggest routines"))
            .unwrap_or(false);
        let span = tracing::Span::current();
        span.record("routine.suggestions.inbox_messages", inbox.len());
        span.record("routine.suggestions.apps", apps.len());
        span.record("routine.suggestions.code", code);
        span.record("routine.suggestions.events", events);
        span.record("routine.suggestions.crm", crm);
        if let BriefPart::Drafts(Some(list)) = part {
            span.record("routine.suggestions.work_streams", list.streams.len());
        }
        Ok(prompt::brief(&prompt::BriefData {
            surfaces,
            trigger,
            inbox: &inbox,
            apps: &apps,
            dismissed: &dismissed,
            timezone: timezone.name(),
            agent_model: &self.briefing.agent_model,
            code,
            events,
            crm,
            guide: self.briefing.guide,
            part,
        }))
    }

    #[tracing::instrument(name = "routine.suggestions.find_work", skip_all, fields(
        agent.session.id = %session,
        routine.suggestions.model = WORK_MODEL,
        routine.suggestions.messages = tracing::field::Empty,
        routine.suggestions.texts = tracing::field::Empty,
        routine.suggestions.sent = tracing::field::Empty,
        routine.suggestions.streams = tracing::field::Empty,
        routine.suggestions.tries = tracing::field::Empty,
    ), err)]
    async fn find_work(&self, user: &MacroUserIdStr<'static>, session: Uuid) -> Result<WorkList> {
        let Some(model) = &self.work else {
            bail!("nothing here finds the work in a person's mail");
        };
        let span = tracing::Span::current();
        // What reached them and what they sent, read side by side.
        let (messages, sent) = tokio::try_join!(
            self.sources
                .inbox_window(user, WORK_DAYS, WORK_MESSAGES, WORK_TEXTS)
                .instrument(tracing::info_span!("routine.suggestions.read_month")),
            self.sources
                .sent_window(user, WORK_DAYS, SENT_MESSAGES, SENT_TEXTS)
                .instrument(tracing::info_span!("routine.suggestions.read_sent")),
        )?;
        span.record("routine.suggestions.messages", messages.len());
        span.record("routine.suggestions.sent", sent.len());
        span.record(
            "routine.suggestions.texts",
            messages
                .iter()
                .filter(|message| message.snippet.is_some())
                .count(),
        );
        let prompt = work::prompt(&messages, &sent, Utc::now());
        let mut tries = 0;
        let list = loop {
            tries += 1;
            // The mail and the list are held nowhere outside the generation:
            // the call records none of what it is told or answers on traces.
            let answer = genai_telemetry::withhold_content(model.complete(
                user,
                session,
                WORK_MODEL,
                prompt.clone(),
                work::schema(),
            ))
            .instrument(tracing::info_span!(
                "routine.suggestions.list_work",
                routine.suggestions.try = tries
            ))
            .await
            .and_then(WorkList::from_answer);
            match answer {
                Ok(list) => break list,
                Err(error) if tries < WORK_TRIES => tracing::warn!(
                    error = %error,
                    "the finding call answered outside the list's shape; asking again"
                ),
                Err(error) => {
                    span.record("routine.suggestions.tries", tries);
                    return Err(error);
                }
            }
        };
        span.record("routine.suggestions.tries", tries);
        span.record("routine.suggestions.streams", list.streams.len());
        Ok(list)
    }

    #[tracing::instrument(name = "routine.suggestions.mine", skip_all, fields(
        agent.session.id = %session,
        suggestion.generation.id = %generation,
        routine.suggestions.messages = tracing::field::Empty,
        routine.suggestions.tasks = tracing::field::Empty,
        routine.suggestions.days = tracing::field::Empty,
        routine.suggestions.rules = tracing::field::Empty,
        routine.suggestions.kept = tracing::field::Empty,
    ), err)]
    async fn mine(
        &self,
        user: &MacroUserIdStr<'static>,
        session: Uuid,
        generation: Uuid,
    ) -> Result<mine::Mined> {
        self.require_flag(user).await?;
        let span = tracing::Span::current();
        // Both or neither: without the tasks, mail they made a task of would
        // read as mail they only archived.
        let (messages, tasks, stored) = tokio::try_join!(
            self.sources
                .month(user, mine::MONTH_DAYS, MINE_MESSAGES)
                .instrument(tracing::info_span!("routine.suggestions.read_month")),
            self.sources
                .email_tasks(user, mine::MONTH_DAYS)
                .instrument(tracing::info_span!("routine.suggestions.read_tasks")),
            self.repo.suggestions(user),
        )?;
        let month = mine::observe(&messages, &tasks, Utc::now());
        let rules = mine::mine(&month, &mine::MineLimits::default());
        let mut mined = mine::Mined {
            messages: messages.len(),
            tasks: tasks.len(),
            days: month.days,
            rules: rules.len(),
            kept: 0,
        };
        span.record("routine.suggestions.messages", mined.messages);
        span.record("routine.suggestions.tasks", mined.tasks);
        span.record("routine.suggestions.days", mined.days);
        span.record("routine.suggestions.rules", mined.rules);
        // One suggestion per thing they do, across months: a routine they
        // have open, dismissed or saved is not offered again.
        let mut offered: HashSet<String> = stored
            .iter()
            .filter(|suggestion| {
                suggestion.evidence.is_some() && suggestion.state != RoutineSuggestionState::Retired
            })
            .filter_map(|suggestion| match &suggestion.pick {
                StoredPick::Routine { routine } => Some(mine::routine::identity(routine)),
                StoredPick::Catalog { .. } => None,
            })
            .collect();
        let principal = CreationPrincipal::User(user.clone());
        for rule in &rules {
            let suggestion = mine::routine::routine(rule, user.as_ref())?;
            if !offered.insert(mine::routine::identity(&suggestion.routine)) {
                continue;
            }
            let check = self
                .actions
                .check_action(&principal, suggestion.routine, Vec::new(), Vec::new(), None)
                .await?;
            if !check.ok {
                tracing::warn!(
                    problems = check.problems.len(),
                    "a routine drawn from mail failed saving's checks"
                );
                continue;
            }
            let checked = CheckedSuggestion {
                surfaces: vec![Surface::Email],
                reason: suggestion.reason,
                keep_probability: suggestion.keep_probability,
                pick: StoredPick::Routine {
                    routine: check.routine,
                },
                // The routines dialog shows it; the Suggestions feed doesn't.
                card: None,
                evidence: Some(suggestion.evidence),
            };
            match self
                .repo
                .add(user, session, generation, &checked, Utc::now())
                .await?
            {
                Kept::Stored(_) => mined.kept += 1,
                Kept::Taken => {}
                Kept::SessionFull | Kept::SuggestionsFull | Kept::NightFull => break,
            }
        }
        span.record("routine.suggestions.kept", mined.kept);
        Ok(mined)
    }

    #[tracing::instrument(name = "routine.suggestions.texts", skip_all, fields(
        routine.suggestions.asked = ids.len(),
        routine.suggestions.drafted = tracing::field::Empty,
    ), err)]
    async fn texts(
        &self,
        user: &MacroUserIdStr<'static>,
        ids: &[Uuid],
        timezone: Tz,
    ) -> Result<Vec<(Uuid, RoutineText)>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let drafted = self.repo.drafted(user, ids).await?;
        tracing::Span::current().record("routine.suggestions.drafted", drafted.len());
        let now = Utc::now();
        Ok(drafted
            .into_iter()
            .map(|(id, routine)| (id, text::routine_text(&routine, timezone, now)))
            .collect())
    }

    async fn suggested(&self, user: &MacroUserIdStr<'static>, session: Uuid) -> Result<u32> {
        self.repo.kept_by(user, session).await
    }

    async fn record(&self, user: &MacroUserIdStr<'static>, report: RoutineGenerationReport) {
        let stored = self.repo.suggestions(user).await.unwrap_or_default();
        // How long after the start the first of this generation's
        // suggestions was kept.
        let first_ms = stored
            .iter()
            .map(|suggestion| suggestion.created_at)
            .filter(|created| *created >= report.started_at)
            .min()
            .map(|first| (first - report.started_at).num_milliseconds().max(0) as u64);
        // Surfaces AI filled with at least one open suggestion; Macro's
        // templates fill the rest.
        let mut filled = 0;
        for surface in &ALL_SURFACES {
            let suggestions = stored
                .iter()
                .filter(|s| s.is_open() && s.surfaces.contains(surface))
                .count();
            filled += usize::from(suggestions > 0);
            // One per surface per generation, for per-surface fill rates.
            tracing::info!(
                event = "routine_suggestions.surface",
                trigger = report.trigger,
                outcome = report.outcome,
                surface = surface_name(*surface),
                filled = suggestions > 0,
                suggestions,
            );
        }
        tracing::info!(
            event = "routine_suggestions.generated",
            trigger = report.trigger,
            outcome = report.outcome,
            sessions = report.sessions,
            kept = report.kept,
            retries = report.retries,
            surfaces_filled = filled,
            first_ms,
            duration_ms = report.duration_ms,
        );
    }

    #[tracing::instrument(name = "routine.suggestions.review", skip_all, fields(
        agent.session.id = tracing::field::Empty,
        suggestion.generation.trace_id = tracing::field::Empty,
        routine.suggestions.count = tracing::field::Empty,
    ), err)]
    async fn review(
        &self,
        principal: &CreationPrincipal,
        correlation: Option<Uuid>,
    ) -> Result<SuggestionReview> {
        let (user, session, _) = self.session(principal, correlation).await?;
        self.require_flag(&user).await?;
        let (stored, kept) = tokio::try_join!(
            self.repo.suggestions(&user),
            self.repo.kept_by(&user, session.session),
        )?;
        let suggestions: Vec<ReviewedSuggestion> = stored
            .iter()
            .map(|suggestion| {
                let shown = for_you(suggestion, false);
                ReviewedSuggestion {
                    id: suggestion.id,
                    surfaces: suggestion.surfaces.clone(),
                    reason: suggestion.reason.clone(),
                    keep_probability: suggestion.keep_probability,
                    state: suggestion.state,
                    created_at: suggestion.created_at,
                    closed_at: suggestion.closed_at(),
                    pick: shown.pick,
                }
            })
            .collect();
        tracing::Span::current().record("routine.suggestions.count", suggestions.len());
        Ok(SuggestionReview {
            suggestions,
            kept_left: MAX_KEPT_PER_SESSION.saturating_sub(kept),
        })
    }

    #[tracing::instrument(name = "routine.suggestions.retire", skip_all, fields(
        agent.session.id = tracing::field::Empty,
        suggestion.generation.trace_id = tracing::field::Empty,
        routine.suggestion.id = %id,
        routine.suggestion.ok = tracing::field::Empty,
    ), err)]
    async fn retire(
        &self,
        principal: &CreationPrincipal,
        correlation: Option<Uuid>,
        id: Uuid,
        request: RetireSuggestion,
    ) -> Result<SuggestOutcome> {
        let (user, session, _) = self.session(principal, correlation).await?;
        self.require_flag(&user).await?;
        let span = tracing::Span::current();
        let Some(reason) = shown_text::line(&request.reason, decode::MAX_REASON_CHARS) else {
            span.record("routine.suggestion.ok", false);
            return Ok(rejected(vec![format!(
                "the reason must be one plain line of at most {} characters",
                decode::MAX_REASON_CHARS
            )]));
        };
        if let Some(detail) = shown_text::personal_detail(&reason) {
            span.record("routine.suggestion.ok", false);
            return Ok(rejected(vec![format!(
                "the reason names {detail}; say why it no longer fits in general terms, \
                 without anyone's details"
            )]));
        }
        let retired = self
            .repo
            .retire(
                &user,
                id,
                session.session,
                session.generation,
                &reason,
                Utc::now(),
            )
            .await?;
        span.record("routine.suggestion.ok", retired);
        if !retired {
            return Ok(rejected(vec![
                "only an open suggestion of the user's is retired; read them with `macro.routines.review()`"
                    .to_owned(),
            ]));
        }
        tracing::info!(event = "routine_suggestions.retired");
        Ok(SuggestOutcome {
            ok: true,
            problems: Vec::new(),
            check: None,
            id: Some(id),
        })
    }

    #[tracing::instrument(name = "routine.suggestions.dismiss", skip_all, fields(
        routine.suggestion.id = %id,
        routine.suggestion.from = tracing::field::Empty,
    ), err)]
    async fn dismiss(&self, user: &MacroUserIdStr<'static>, id: Uuid) -> Result<()> {
        self.require_flag(user).await?;
        let span = tracing::Span::current();
        if let Some(transition) = self.repo.dismiss(user, id).await? {
            span.record("routine.suggestion.from", SuggestionFrom::ForYou.as_ref());
            // Dismissing never refuses; one dismissed or saved already stays.
            if transition != Transition::Move(RoutineSuggestionState::Dismissed) {
                return Ok(());
            }
            let stored = self.repo.suggestions(user).await.unwrap_or_default();
            let origin = origin_of(&stored, user, id);
            tracing::info!(
                event = "routine_suggestions.dismissed",
                from = "for_you",
                kind = origin.map_or("unknown", |origin| origin.kind),
                surface = origin.and_then(|origin| origin.surface),
            );
            return Ok(());
        }
        let Some(routine) = CATALOG
            .iter()
            .find(|routine| template_id(user, routine.key) == id)
        else {
            bail!(ActionPolicyError::NotFound);
        };
        self.repo.dismiss_template(user, routine.key).await?;
        span.record("routine.suggestion.from", SuggestionFrom::Macro.as_ref());
        let origin = template_origin(routine.surfaces);
        tracing::info!(
            event = "routine_suggestions.dismissed",
            from = origin.from,
            kind = origin.kind,
            surface = origin.surface,
        );
        Ok(())
    }

    #[tracing::instrument(name = "routine.suggestions.suggest", skip_all, fields(
        routine.suggestion.kind = request.kind_name(),
        agent.session.id = tracing::field::Empty,
        suggestion.generation.trace_id = tracing::field::Empty,
        routine.suggestion.ok = tracing::field::Empty,
        routine.suggestion.problems = tracing::field::Empty,
        routine.suggestion.id = tracing::field::Empty,
    ), err)]
    async fn suggest(
        &self,
        principal: &CreationPrincipal,
        correlation: Option<Uuid>,
        request: SuggestRequest,
    ) -> Result<SuggestOutcome> {
        let span = tracing::Span::current();
        let (user, session, allowed) = self.session(principal, correlation).await?;
        self.require_flag(&user).await?;
        let kind = request.kind_name();
        let surface = match &request {
            SuggestRequest::Catalog { surfaces, .. } | SuggestRequest::Routine { surfaces, .. } => {
                surfaces.first().map(|surface| surface_name(*surface))
            }
        };
        let outcome = self
            .keep(principal, &user, &session, &allowed, request)
            .await?;
        span.record("routine.suggestion.ok", outcome.ok);
        span.record("routine.suggestion.problems", outcome.problems.len());
        if let Some(id) = outcome.id {
            span.record("routine.suggestion.id", id.to_string());
        }
        tracing::info!(
            event = "routine_suggestions.suggested",
            kind,
            surface,
            ok = outcome.ok,
            problems = outcome.problems.len(),
        );
        Ok(outcome)
    }
}

/// What suggestion `id`, made to `user`, was: one of AI's in `stored`, or
/// one of Macro's templates.
fn origin_of(
    stored: &[StoredSuggestion],
    user: &MacroUserIdStr<'_>,
    id: Uuid,
) -> Option<SuggestionOrigin> {
    if let Some(suggestion) = stored.iter().find(|suggestion| suggestion.id == id) {
        return Some(SuggestionOrigin {
            from: SuggestionFrom::ForYou.as_ref(),
            kind: match suggestion.pick {
                StoredPick::Catalog { .. } => "catalog",
                StoredPick::Routine { .. } => "routine",
            },
            surface: suggestion
                .surfaces
                .first()
                .map(|surface| surface_name(*surface)),
        });
    }
    CATALOG
        .iter()
        .find(|routine| template_id(user, routine.key) == id)
        .map(|routine| template_origin(routine.surfaces))
}

fn template_origin(surfaces: &[Surface]) -> SuggestionOrigin {
    SuggestionOrigin {
        from: SuggestionFrom::Macro.as_ref(),
        kind: "catalog",
        surface: surfaces.first().map(|surface| surface_name(*surface)),
    }
}

/// [`SuggestionOrigins`] from the stored suggestions and Macro's catalog.
pub struct StoredSuggestionOrigins<Repo>(pub Arc<Repo>);

#[async_trait::async_trait]
impl<Repo: SuggestionRepo> SuggestionOrigins for StoredSuggestionOrigins<Repo> {
    async fn origin(
        &self,
        owner: &MacroUserIdStr<'static>,
        suggestion: Uuid,
    ) -> Result<Option<SuggestionOrigin>> {
        let stored = self.0.suggestions(owner).await?;
        Ok(origin_of(&stored, owner, suggestion))
    }
}

/// A surface's wire name, for log fields.
fn surface_name(surface: Surface) -> &'static str {
    match surface {
        Surface::Email => "email",
        Surface::Calendar => "calendar",
        Surface::Tasks => "tasks",
        Surface::Files => "files",
        Surface::Crm => "crm",
        Surface::Chat => "chat",
        Surface::Calls => "calls",
        Surface::Reviews => "reviews",
        Surface::Agents => "agents",
    }
}

fn session_full() -> String {
    format!("you suggested {MAX_KEPT_PER_SESSION} routines; that is enough, stop now")
}

fn rejected(problems: Vec<String>) -> SuggestOutcome {
    SuggestOutcome {
        ok: false,
        problems,
        check: None,
        id: None,
    }
}

/// Per surface (only `surface`, when given), AI's open suggestions best
/// first, then catalog routines marked `suggest` as Macro's templates, to
/// [`PER_SURFACE`], or drafted routines to `drafted_cap`. Skips AI's
/// suggestions that aren't open, and a template the person dismissed, saved
/// a routine from (`saved_from`) or AI already picked. Each suggestion
/// appears once, in the order its first surface reached it.
///
/// With `mined_only`, Email shows only routines drawn from the person's own
/// mail ([`mine`]), to [`mine::MAX_RULES`], and nothing when there are none:
/// no other suggestion or template lists Email among its surfaces.
pub fn fill(
    user: &MacroUserIdStr<'_>,
    stored: &[StoredSuggestion],
    dismissed_templates: &[String],
    saved_from: &[Uuid],
    surface: Option<Surface>,
    drafted_cap: usize,
    mined_only: bool,
) -> Vec<RoutineSuggestion> {
    let saved: HashSet<&Uuid> = saved_from.iter().collect();
    // Catalog keys AI picked (open, dismissed or saved) never show again as
    // Macro's templates.
    let picked: HashSet<&str> = stored
        .iter()
        .filter_map(|suggestion| match &suggestion.pick {
            StoredPick::Catalog { key, .. } => Some(key.as_str()),
            StoredPick::Routine { .. } => None,
        })
        .collect();
    let mut open: Vec<&StoredSuggestion> = stored
        .iter()
        .filter(|suggestion| suggestion.is_open())
        .collect();
    // Drafted routines first, then catalog picks, each best first; a second
    // one with the same catalog key or name is left out.
    open.sort_by(|a, b| {
        drafted(b)
            .cmp(&drafted(a))
            .then(b.keep_probability.total_cmp(&a.keep_probability))
    });
    let mut names: HashSet<String> = HashSet::new();
    open.retain(|suggestion| names.insert(suggestion_name(suggestion)));
    let on_by_default: HashSet<Uuid> = open
        .iter()
        .filter(|suggestion| match &suggestion.pick {
            StoredPick::Catalog { key, .. } => {
                suggestion.keep_probability >= ON_BY_DEFAULT_KEEP
                    && routine_program::catalog_routine(key)
                        .is_some_and(|routine| routine.safe_default && !routine.affects_others)
            }
            StoredPick::Routine { .. } => false,
        })
        .take(MAX_ON_BY_DEFAULT)
        .map(|suggestion| suggestion.id)
        .collect();
    let surfaces: Vec<Surface> = match surface {
        Some(surface) => vec![surface],
        None => ALL_SURFACES.to_vec(),
    };
    let mut shown: Vec<RoutineSuggestion> = Vec::new();
    let mut ids: HashSet<Uuid> = HashSet::new();
    for surface in surfaces {
        let mut count = shown
            .iter()
            .filter(|suggestion| suggestion.surfaces.contains(&surface))
            .count();
        if mined_only && surface == Surface::Email {
            for suggestion in open
                .iter()
                .filter(|s| s.evidence.is_some() && s.surfaces.contains(&surface))
            {
                if count >= mine::MAX_RULES {
                    break;
                }
                if ids.insert(suggestion.id) {
                    shown.push(for_you(suggestion, false));
                    count += 1;
                }
            }
            continue;
        }
        for suggestion in open.iter().filter(|s| s.surfaces.contains(&surface)) {
            let cap = if drafted(suggestion) {
                drafted_cap.max(PER_SURFACE)
            } else {
                PER_SURFACE
            };
            if count >= cap {
                continue;
            }
            if ids.insert(suggestion.id) {
                shown.push(for_you(suggestion, on_by_default.contains(&suggestion.id)));
                count += 1;
            }
        }
        for routine in CATALOG.iter().filter(|routine| {
            routine.suggest
                && routine.surfaces.contains(&surface)
                && !picked.contains(routine.key)
                && !dismissed_templates.iter().any(|key| key == routine.key)
        }) {
            if count >= PER_SURFACE {
                break;
            }
            let id = template_id(user, routine.key);
            if saved.contains(&id) {
                continue;
            }
            if ids.insert(id) {
                shown.push(RoutineSuggestion {
                    id,
                    from: SuggestionFrom::Macro,
                    surfaces: routine.surfaces.to_vec(),
                    reason: None,
                    keep_probability: None,
                    on_by_default: false,
                    evidence: None,
                    pick: SuggestedPick::Catalog {
                        key: routine.key.to_owned(),
                        knobs: serde_json::Map::new(),
                    },
                });
                count += 1;
            }
        }
    }
    if mined_only {
        shown.retain_mut(|suggestion| {
            if suggestion.evidence.is_none() {
                suggestion
                    .surfaces
                    .retain(|surface| *surface != Surface::Email);
            }
            !suggestion.surfaces.is_empty()
        });
    }
    shown
}

fn drafted(suggestion: &StoredSuggestion) -> bool {
    matches!(suggestion.pick, StoredPick::Routine { .. })
}

/// What two suggestions share when they are the same routine: a catalog
/// pick's title (its key names one title), a drafted routine's name.
fn suggestion_name(suggestion: &StoredSuggestion) -> String {
    match &suggestion.pick {
        StoredPick::Catalog { key, .. } => routine_program::catalog_routine(key)
            .map_or(key.as_str(), |routine| routine.title)
            .trim()
            .to_lowercase(),
        StoredPick::Routine { routine } => routine.name.trim().to_lowercase(),
    }
}

fn for_you(suggestion: &StoredSuggestion, on_by_default: bool) -> RoutineSuggestion {
    RoutineSuggestion {
        id: suggestion.id,
        from: SuggestionFrom::ForYou,
        surfaces: suggestion.surfaces.clone(),
        reason: Some(suggestion.reason.clone()),
        keep_probability: Some(suggestion.keep_probability),
        on_by_default,
        evidence: suggestion.evidence.clone(),
        pick: match &suggestion.pick {
            StoredPick::Catalog { key, knobs } => SuggestedPick::Catalog {
                key: key.clone(),
                knobs: knobs.clone(),
            },
            StoredPick::Routine { routine } => SuggestedPick::Routine {
                routine: routine.clone(),
            },
        },
    }
}
