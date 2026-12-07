//! Classifying threads and reading Focus back.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use chrono::{DateTime, Duration, Utc};
use chrono_tz::Tz;
use futures::{StreamExt as _, stream};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use tracing::{Instrument as _, field::Empty};
use uuid::Uuid;

use super::{
    dates::focus_dates,
    input::{due_date_input, jev_input, last_written_on},
    models::{
        CheckOutcome, FocusAnswers, FocusCheck, FocusDates, FocusInbox, FocusInboxOwner,
        FocusInboxProgress, FocusMessage, FocusRecord, FocusThread, FocusVerdict, PagedThread,
        StaleCursor, StalePhase, StaleQuery, StaleThread, StoredClassification, ThreadDates,
        ThreadFocus,
    },
    ports::{
        ClassifierLane, DueDateExtractor, FocusClassifier, FocusClassifierError, FocusEnrollment,
        FocusNotifier, FocusStore, ProfileSource,
    },
    questions::FOCUS_QUESTIONS,
    rule::{FOCUS_RULE_VERSION, decide},
    signals::signals,
};

/// Most Focus threads one list returns; one hydration batch.
const MAX_FOCUS_THREADS: i64 = 500;
/// Longest window the Focus list looks back over, in days.
const MAX_WINDOW_DAYS: u16 = 90;
/// Days the owner waits on an answer before a thread they wrote last on comes
/// back to Focus to follow up.
const FOLLOW_UP_AFTER_DAYS: i64 = 3;
/// Rejections in a row that end a sweep: the classifier is refusing every
/// request (a revoked key, say), not one thread.
const MAX_REJECTIONS_IN_A_ROW: usize = 5;
/// Longest a due date holds up storing a classification.
const DUE_DATE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// What happened to one thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassifyOutcome {
    /// Classified and stored.
    Classified(FocusVerdict),
    /// The stored answers were decided again under the current rule, without
    /// calling the classifier.
    Redecided(FocusVerdict),
    /// Already classified at its latest message under the current rule.
    UpToDate,
    /// The thread is gone, or has no message from anyone but the owner.
    Missing,
    /// The thread is out of the inbox, or outside the signal inbox without
    /// being key mail right now.
    NotSignal,
    /// Nobody whose Focus tab shows the inbox is in the rollout (which leaves
    /// out people away from Macro), so nothing left the system.
    NotEnabled,
    /// The classifier was unavailable; a later sweep retries.
    Unavailable,
    /// The classifier refused the thread.
    Rejected,
}

/// Counts from one sweep.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SweepReport {
    /// Inboxes swept: those in the rollout.
    pub inboxes: usize,
    /// Inboxes left out because their place in the rollout could not be
    /// read; the next sweep tries them again.
    pub inboxes_unknown: usize,
    /// Inboxes a thread found out of the rollout partway through, because who
    /// reads them changed since they were found in it; their other threads
    /// wait for a sweep or a backfill that finds them in again.
    pub inboxes_left: usize,
    /// Inboxes whose stale threads could not be read, as when the read timed
    /// out; the sweep goes on to the others and the next sweep tries them
    /// again.
    pub inboxes_failed: usize,
    /// Inboxes whose stale threads were all read, not only those with recent
    /// mail: each about once a day, and every inbox in the first sweep after a
    /// start.
    pub inboxes_read_in_full: usize,
    /// Inboxes left at [`SWEEP_PAGES`] with pages unread. A read in full goes
    /// on from there in the next sweep.
    pub inboxes_read_partway: usize,
    /// Threads the sweep's stale reads ruled out by their mail alone and
    /// recorded as checked, without reading them one by one.
    pub ruled_out: usize,
    /// Threads the stale reads left for the service to check.
    pub candidates: usize,
    /// Threads classified.
    pub classified: usize,
    /// Threads decided again from stored answers, without the classifier.
    pub redecided: usize,
    /// Threads checked and skipped as up to date, missing, not signal or not
    /// enabled.
    pub skipped: usize,
    /// Threads that failed. A rejected thread waits for new mail or for its
    /// check to come due; any other failure is retried by the next sweep.
    pub failed: usize,
    /// Whether the sweep stopped early because the classifier was unavailable
    /// or kept rejecting requests.
    pub stopped_early: bool,
}

/// One look at every connected inbox's place in the rollout.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnrolledInboxes {
    /// Inboxes in the rollout.
    pub enrolled: Vec<FocusInboxOwner>,
    /// Inboxes whose place could not be read; the next look tries again.
    pub unknown: Vec<Uuid>,
}

/// Which newly classified mail gets its due date read, for a thread that can be
/// in Focus for a reason other than a calendar hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DueDates {
    /// Every thread's.
    Read,
    /// Only a thread's whose latest mail is from this time on; older ones store
    /// no date. For the old mail a backfill reaches past the top of the tab,
    /// where a date costs more than it shows; the thread's next mail reads one.
    ReadSince(DateTime<Utc>),
}

impl DueDates {
    /// Whether a thread last active at `latest_at` gets its due date read.
    fn reads(self, latest_at: DateTime<Utc>) -> bool {
        match self {
            Self::Read => true,
            Self::ReadSince(since) => latest_at >= since,
        }
    }
}

/// Threads one stale read takes from an inbox, fresh or stale: what bounds
/// each read's cost, whatever the inbox's size.
const STALE_PAGE: i64 = 250;
/// Distinct recipients of one sent message whose ruled-out threads are read
/// again; the rest wait for their checks to come due.
const MAX_RECHECK_SENDERS: usize = 20;
/// Pages in a row with nothing to check that a phase reads ahead of the
/// others' threads. Its index also holds threads an earlier phase covers (a
/// received thread the owner replied to sorts among the sent ones), so its
/// cursor can stay ahead of them for many pages; past this, it goes after
/// every phase that has not, until it finds a thread to check.
const DRY_PAGES_AHEAD: usize = 4;
/// Pages one sweep reads from one inbox: what bounds a sweep's reads where
/// the threads to check are few among many ruled out, as in an inbox's first
/// read in full. A read in full that has more goes on from where it stopped
/// in the next sweep, after a walk of the inbox's recent mail that takes at
/// most half of them.
const SWEEP_PAGES: usize = 40;

/// How often the sweep reads each inbox's stale threads in full. In between
/// it reads only threads with mail since its last read (see [`REREAD_MARGIN`])
/// and signal threads: the others had the same mail when last read in full, so what can
/// put them in now is the owner writing to a sender for the first time, or a
/// thread back in the inbox without new mail, which waits for the next full
/// read. A full read costs a page read per message in the window's threads,
/// which are seldom in memory an hour on.
const FULL_READ_EVERY: Duration = Duration::days(1);

/// How far before an inbox's last read that got through a sweep between full
/// reads looks for mail, so mail that syncs a little late is still read; mail
/// later than that waits for the next full read. A read that fails or stops
/// short records nothing, so the next sweep reads from the same point; one
/// where a thread's check hit an error goes on from that point for up to
/// [`FULL_READ_EVERY`].
const REREAD_MARGIN: Duration = Duration::hours(2);

/// How long before a backfill fills an inbox its read in full counts as made:
/// a share of [`FULL_READ_EVERY`] set by the inbox, so the inboxes a rollout
/// step or a first start fills come due again spread over the day, not in
/// one sweep.
fn full_read_offset(link_id: Uuid) -> Duration {
    let every = u128::try_from(FULL_READ_EVERY.num_seconds())
        .unwrap_or(1)
        .max(1);
    Duration::seconds(i64::try_from(link_id.as_u128() % every).unwrap_or_default())
}

/// How one inbox's stale threads are walked.
#[derive(Clone, Copy)]
struct Walk {
    since: DateTime<Utc>,
    /// Only threads with mail since then, and signal threads; all of them
    /// when `None`.
    mail_since: Option<DateTime<Utc>>,
    /// Threads each stale read takes, fresh or stale.
    page: i64,
    /// Checks the whole sweep may make; no limit when `None`. Threads a stale
    /// read rules out don't count.
    budget: Option<i64>,
    /// Pages read from each inbox; no limit when `None`.
    pages: Option<usize>,
    /// Threads at the classifier at once.
    at_once: usize,
    due_dates: DueDates,
}

/// Where one phase of a walk goes on from: after this thread in its order, or
/// from the top for `None`.
type PhaseFrom = (StalePhase, Option<StaleCursor>);

/// A read in full that a sweep left partway, for the next sweep to go on with.
#[derive(Clone)]
struct ReadPartway {
    /// When the read began, which counts as when it was made once it ends.
    began: DateTime<Utc>,
    /// The phases with threads left.
    phases: Vec<PhaseFrom>,
}

/// One phase of a walk, as far as it has been read.
struct PhaseRead {
    query: StaleQuery,
    /// The last thread in the phase's order handed to a check, or where the
    /// walk started it: a walk that goes on later starts after it.
    handled: Option<StaleCursor>,
    /// Read and not yet checked, in the phase's order.
    threads: VecDeque<PagedThread>,
    /// Whether the phase has pages left.
    more: bool,
    /// Pages read in a row that held nothing to check.
    dry: usize,
}

impl PhaseRead {
    /// Where a later walk goes on with this phase, unless it has nothing left.
    fn left(&self) -> Option<PhaseFrom> {
        if self.threads.is_empty() {
            self.more.then_some((self.query.phase, self.query.after))
        } else {
            Some((self.query.phase, self.handled))
        }
    }

    /// Where the phase's next thread to check sits in its order, at most:
    /// the first one read, else the end of the last page while pages are
    /// left. `None` once the phase has nothing left.
    fn next_at(&self) -> Option<(DateTime<Utc>, Uuid)> {
        match self.threads.front() {
            Some(head) => Some((head.at, head.thread.thread_id)),
            None if self.more => Some(
                self.query
                    .after
                    .map_or((DateTime::<Utc>::MAX_UTC, Uuid::max()), |after| {
                        (after.at, after.thread_id)
                    }),
            ),
            None => None,
        }
    }
}

/// How a walk through one inbox's stale threads ended.
enum WalkEnd {
    /// Every page was read, though a thread may have failed to classify.
    Read,
    /// The inbox left the rollout partway; the sweep goes on to the next.
    Left,
    /// The sweep stops here: out of budget, or the classifier said to stop.
    Stop,
    /// The walk read its pages with more left; the sweep goes on to the next.
    Partway,
}

/// Where one sweep stands as it moves from inbox to inbox.
#[derive(Default)]
struct SweepProgress {
    report: SweepReport,
    /// Threads checked so far, against the sweep's limit.
    checks: i64,
    rejections_in_a_row: usize,
    /// Stale reads made so far, against an inbox's [`SWEEP_PAGES`].
    pages: usize,
    /// Whether a walk of the inbox being swept failed to read part of it,
    /// counted once per inbox however many of its walks did.
    inbox_failed: bool,
    /// Threads whose check hit an error, which unlike a rejection records
    /// nothing, so the thread is stale again for the next sweep.
    errors: usize,
}

/// Classifies threads for inboxes in the Focus rollout: those with anyone
/// whose Focus tab shows them in it.
pub struct FocusService<S, P, C, N, D, E> {
    store: S,
    profiles: P,
    classifier: C,
    notifier: N,
    due_dates: D,
    enrollment: E,
    /// Reads in full a sweep left at [`SWEEP_PAGES`], by inbox. In memory: after
    /// a start the read begins again from the newest threads.
    reads_partway: Mutex<HashMap<Uuid, ReadPartway>>,
    /// Inboxes being backfilled, which the sweep leaves to the backfill so no
    /// thread goes to the classifier twice at once.
    backfilling: Mutex<HashSet<Uuid>>,
}

/// Marks an inbox as backfilling until dropped, however the backfill ends.
struct Backfilling<'a> {
    inboxes: &'a Mutex<HashSet<Uuid>>,
    link_id: Uuid,
}

impl Drop for Backfilling<'_> {
    fn drop(&mut self) {
        self.inboxes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.link_id);
    }
}

impl<S, P, C, N, D, E> FocusService<S, P, C, N, D, E>
where
    S: FocusStore,
    P: ProfileSource,
    C: FocusClassifier,
    N: FocusNotifier,
    D: DueDateExtractor,
    E: FocusEnrollment,
{
    /// Classify only inboxes whose owner or a user they are linked to
    /// `enrollment` puts in the rollout.
    pub fn new(
        store: S,
        profiles: P,
        classifier: C,
        notifier: N,
        due_dates: D,
        enrollment: E,
    ) -> Self {
        Self {
            store,
            profiles,
            classifier,
            notifier,
            due_dates,
            enrollment,
            reads_partway: Mutex::default(),
            backfilling: Mutex::default(),
        }
    }

    fn backfilling(&self) -> MutexGuard<'_, HashSet<Uuid>> {
        self.backfilling
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn reads_partway(&self) -> MutexGuard<'_, HashMap<Uuid, ReadPartway>> {
        self.reads_partway
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether inbox `link_id` is in the rollout now.
    ///
    /// An inbox is in when anyone whose Focus tab shows it is: its owner or a
    /// user it is linked to, so a linked inbox follows the flag of the person
    /// reading it. Their places are read owner first, and the first one in
    /// settles it. A place that can't be read leaves the answer unknown only
    /// when nobody else's says yes.
    async fn is_enrolled(
        &self,
        owner: &MacroUserIdStr<'static>,
        delegates: &[MacroUserIdStr<'static>],
    ) -> Result<bool, Report> {
        let mut enrolled = false;
        let mut unknown = None;
        for reader in std::iter::once(owner).chain(delegates) {
            match self.enrollment.is_enrolled(reader).await {
                Ok(true) => {
                    enrolled = true;
                    break;
                }
                Ok(false) => {}
                Err(error) => {
                    unknown.get_or_insert(error);
                }
            }
        }
        if !enrolled && let Some(error) = unknown {
            return Err(error);
        }
        Ok(enrolled)
    }

    /// Classify a thread as it stands now. Safe to call repeatedly: a thread
    /// already classified at its latest message under the current rule is left
    /// alone, and one classified under an older rule is decided again from its
    /// stored answers without calling the classifier.
    pub async fn classify_thread(&self, thread_id: Uuid) -> Result<ClassifyOutcome, Report> {
        self.classify(thread_id, true, ClassifierLane::Live).await
    }

    /// [`Self::classify_thread`], reading the due date of newly classified mail
    /// only when `read_due_date`, and asking the classifier on `lane`.
    #[tracing::instrument(
        name = "classify_thread",
        skip(self),
        err,
        fields(
            is_focus = tracing::field::Empty,
            pinned = tracing::field::Empty,
            calendar_held = tracing::field::Empty,
            awaiting_reply = tracing::field::Empty,
            category = tracing::field::Empty,
            importance = tracing::field::Empty,
            importance_rate = tracing::field::Empty,
            redecided = tracing::field::Empty,
        )
    )]
    async fn classify(
        &self,
        thread_id: Uuid,
        read_due_date: bool,
        lane: ClassifierLane,
    ) -> Result<ClassifyOutcome, Report> {
        let Some(inbox) = self.store.thread_inbox(thread_id).await? else {
            return Ok(ClassifyOutcome::Missing);
        };
        if !inbox.inbox_visible {
            return Ok(ClassifyOutcome::NotSignal);
        }
        // Checked after the single-row read, and before any message content.
        if !self.is_enrolled(&inbox.owner, &inbox.delegates).await? {
            return Ok(ClassifyOutcome::NotEnabled);
        }
        // Recorded below for outcomes that only new mail, or a change the check
        // keeps, can alter. Never for one that depends on who reads the inbox.
        let checked = Checked::of(&inbox);
        let mail = self.store.thread_mail(&inbox).await?;
        let thread = FocusThread::new(inbox, mail);
        let Some(latest) = thread.messages.last() else {
            return Ok(self.checked(checked, CheckOutcome::Missing).await);
        };
        if thread.messages.iter().all(|message| message.is_sent) {
            return Ok(self.checked(checked, CheckOutcome::Missing).await);
        }
        let stored = thread
            .classified
            .as_ref()
            .filter(|stored| stored.message_id == latest.id);
        if stored.is_some_and(|stored| stored.rule_version == FOCUS_RULE_VERSION) {
            return Ok(self.checked(checked, CheckOutcome::UpToDate).await);
        }
        let signals = signals(&thread);
        // Same mail, older rule: nothing new for the classifier or the due date
        // extractor to read, so the stored dates stand.
        if let Some(StoredClassification {
            answers: Some(answers),
            model,
            dates,
            ..
        }) = stored
        {
            let verdict = decide(answers, &signals);
            let saved = self
                .save_verdict(&thread, latest, verdict, *answers, model.clone(), *dates)
                .await?;
            if !saved {
                return Ok(self.checked(checked, CheckOutcome::UpToDate).await);
            }
            record_verdict(&verdict, true);
            return Ok(ClassifyOutcome::Redecided(verdict));
        }
        if !thread.is_signal && !signals.is_key_mail(Utc::now()) {
            return Ok(self.checked(checked, CheckOutcome::NotSignal).await);
        }

        // The profile only sharpens the answers; classify without it rather than not at all.
        let profile = self
            .profiles
            .profile(&thread.owner)
            .await
            .inspect_err(|error| tracing::warn!(error = ?error, "focus profile unavailable"))
            .ok()
            .flatten();
        let input = jev_input(&thread, profile.as_deref());
        let probabilities = match self
            .classifier
            .answer(
                &thread.owner,
                thread.thread_id,
                &input,
                &FOCUS_QUESTIONS,
                lane,
            )
            .await
        {
            Ok(probabilities) => probabilities,
            Err(FocusClassifierError::Unavailable) => return Ok(ClassifyOutcome::Unavailable),
            Err(FocusClassifierError::Rejected) => {
                return Ok(self.checked(checked, CheckOutcome::Rejected).await);
            }
        };
        let Some(answers) = FocusAnswers::from_probabilities(&probabilities) else {
            tracing::warn!(
                answers = probabilities.len(),
                "focus classifier returned the wrong number of answers"
            );
            return Ok(self.checked(checked, CheckOutcome::Rejected).await);
        };
        let verdict = decide(&answers, &signals);
        let model = self.classifier.model().to_owned();
        let dates = if read_due_date {
            self.dates(&thread, &verdict, &answers, latest.at).await
        } else {
            FocusDates::default()
        };
        let saved = self
            .save_verdict(&thread, latest, verdict, answers, model, dates)
            .await?;
        if !saved {
            // A concurrent classification of a later message won.
            return Ok(self.checked(checked, CheckOutcome::UpToDate).await);
        }
        record_verdict(&verdict, false);
        Ok(ClassifyOutcome::Classified(verdict))
    }

    /// Record that a thread was checked without storing a classification, and
    /// return the matching outcome. A check that can't be recorded only costs
    /// a later read of the thread.
    async fn checked(&self, checked: Option<Checked>, outcome: CheckOutcome) -> ClassifyOutcome {
        if let Some(Checked {
            thread_id,
            latest_at,
            is_signal,
            inbox_visible,
            read_at,
        }) = checked
        {
            let check = FocusCheck {
                thread_id,
                latest_at,
                is_signal,
                inbox_visible,
                read_at,
                outcome,
            };
            let _ = self.store.record_check(&check).await.inspect_err(
                |error| tracing::warn!(error = ?error, %thread_id, "focus check not recorded"),
            );
        }
        match outcome {
            CheckOutcome::RuledOut | CheckOutcome::NotSignal => ClassifyOutcome::NotSignal,
            CheckOutcome::Missing => ClassifyOutcome::Missing,
            CheckOutcome::UpToDate => ClassifyOutcome::UpToDate,
            CheckOutcome::Rejected => ClassifyOutcome::Rejected,
        }
    }

    /// What newly classified mail says about a thread's days, for a thread that
    /// can be in Focus for a reason other than a calendar hold, and when they take
    /// effect for its owner. A failure costs the dates, never the classification,
    /// and the wait for them is bounded.
    async fn dates(
        &self,
        thread: &FocusThread,
        verdict: &FocusVerdict,
        answers: &FocusAnswers,
        latest_at: DateTime<Utc>,
    ) -> FocusDates {
        if !verdict.is_focus && !verdict.awaiting_reply {
            return FocusDates::default();
        }
        let span = tracing::info_span!(
            "email_focus.due_date",
            thread_id = %thread.thread_id,
            messages = Empty,
            outcome = Empty,
            event_found = Empty,
            event_counts = Empty,
            otel.status_code = Empty,
        );
        let extraction = async {
            // Only sharpens which day a message counts from and when a day begins
            // for the owner; carry on without it.
            let time_zone = self
                .profiles
                .time_zone(&thread.owner)
                .await
                .inspect_err(|error| tracing::warn!(error = ?error, "owner time zone unavailable"))
                .ok()
                .flatten()
                .and_then(|name| name.parse::<Tz>().ok());
            let input = due_date_input(thread, time_zone);
            tracing::Span::current().record("messages", input.messages.len());
            if input.messages.is_empty() {
                return Ok((ThreadDates::default(), time_zone));
            }
            self.due_dates
                .dates(&thread.owner, thread.thread_id, &input)
                .await
                .map(|dates| (dates, time_zone))
        };
        async {
            let current = tracing::Span::current();
            match tokio::time::timeout(DUE_DATE_TIMEOUT, extraction).await {
                Ok(Ok((dates, time_zone))) => {
                    current.record(
                        "outcome",
                        if dates.due_on.is_some() {
                            "due"
                        } else {
                            "no_date"
                        },
                    );
                    current.record("event_found", dates.event_on.is_some());
                    let last_written_on = last_written_on(thread, time_zone);
                    let dates = focus_dates(
                        dates,
                        time_zone,
                        verdict,
                        answers,
                        latest_at,
                        last_written_on,
                    );
                    // Whether the meeting's day decides when the thread leaves.
                    current.record("event_counts", dates.event_over_at.is_some());
                    dates
                }
                Ok(Err(error)) => {
                    current.record("outcome", "failed");
                    current.record("otel.status_code", "error");
                    tracing::warn!(error = ?error, "focus due date unavailable");
                    FocusDates::default()
                }
                Err(_) => {
                    current.record("outcome", "timeout");
                    current.record("otel.status_code", "error");
                    tracing::warn!("focus due date timed out");
                    FocusDates::default()
                }
            }
        }
        .instrument(span)
        .await
    }

    async fn save_verdict(
        &self,
        thread: &FocusThread,
        latest: &FocusMessage,
        verdict: FocusVerdict,
        answers: FocusAnswers,
        model: String,
        dates: FocusDates,
    ) -> Result<bool, Report> {
        let stored = self
            .store
            .save(&FocusRecord {
                thread_id: thread.thread_id,
                link_id: thread.link_id,
                classified_message_id: latest.id,
                classified_message_ts: latest.at,
                verdict,
                answers,
                model,
                classified_at: Utc::now(),
                dates,
            })
            .await?;
        if stored {
            self.notifier.focus_changed(&thread.owner, thread.link_id);
        }
        Ok(stored)
    }

    /// Which connected inboxes are in the rollout now, checking up to
    /// `checks_at_once` inboxes at a time, so a person who joins is found
    /// without mail of theirs arriving.
    #[tracing::instrument(
        name = "email_focus.enrollment_scan",
        skip(self),
        err,
        fields(inboxes = Empty, enrolled = Empty, unknown = Empty)
    )]
    pub async fn enrolled_inboxes(&self, checks_at_once: usize) -> Result<EnrolledInboxes, Report> {
        let inboxes = self.store.syncing_inboxes().await?;
        let span = tracing::Span::current();
        span.record("inboxes", inboxes.len());
        let mut checks = stream::iter(inboxes)
            .map(|inbox| async move {
                let enrolled = self.is_enrolled(&inbox.owner, &inbox.delegates).await;
                (inbox, enrolled)
            })
            .buffer_unordered(checks_at_once.max(1));
        let mut found = EnrolledInboxes::default();
        while let Some((inbox, enrolled)) = checks.next().await {
            match enrolled {
                Ok(true) => found.enrolled.push(inbox),
                Ok(false) => {}
                Err(error) => {
                    tracing::warn!(error = ?error, link_id = %inbox.link_id, "focus rollout unknown for an inbox");
                    found.unknown.push(inbox.link_id);
                }
            }
        }
        span.record("enrolled", found.enrolled.len());
        span.record("unknown", found.unknown.len());
        Ok(found)
    }

    /// Classify every stale thread in `inbox` from the last `window`, newest
    /// first, `at_once` at a time: what fills an inbox that just joined the
    /// rollout. `due_dates` says whether newly classified mail gets a due
    /// date. Stops on the same signs as a sweep, and the sweep leaves
    /// the inbox alone meanwhile. An inbox outside the rollout gets nothing.
    #[tracing::instrument(
        name = "email_focus.backfill",
        skip(self, inbox),
        err,
        fields(
            link_id = %inbox.link_id,
            candidates = Empty,
            classified = Empty,
            stopped_early = Empty,
        )
    )]
    pub async fn backfill(
        &self,
        inbox: &FocusInboxOwner,
        window: Duration,
        at_once: usize,
        due_dates: DueDates,
    ) -> Result<SweepReport, Report> {
        let mut progress = SweepProgress::default();
        if !self.is_enrolled(&inbox.owner, &inbox.delegates).await? {
            return Ok(progress.report);
        }
        self.backfilling().insert(inbox.link_id);
        let _backfilling = Backfilling {
            inboxes: &self.backfilling,
            link_id: inbox.link_id,
        };
        progress.report.inboxes = 1;
        let walk = Walk {
            since: Utc::now() - window,
            mail_since: None,
            page: STALE_PAGE,
            budget: None,
            pages: None,
            at_once: at_once.max(1),
            due_dates,
        };
        self.sweep_inbox(inbox.link_id, &walk, None, &mut progress)
            .await?;
        let span = tracing::Span::current();
        span.record("candidates", progress.report.candidates);
        span.record("classified", progress.report.classified);
        span.record("stopped_early", progress.report.stopped_early);
        Ok(progress.report)
    }

    /// Every inbox the worker has started to fill, and how far it got.
    pub async fn inbox_progress(&self) -> Result<Vec<FocusInboxProgress>, Report> {
        self.store.inbox_progress().await
    }

    /// Record that a backfill begun at `started` filled the top of inbox
    /// `link_id`'s Focus tab.
    pub async fn top_filled(&self, link_id: Uuid, started: DateTime<Utc>) -> Result<(), Report> {
        self.store.inbox_top_filled(link_id, started).await
    }

    /// Record that a backfill begun at `started` read inbox `link_id`'s whole
    /// window, as `report` says, so the sweep covers the inbox from now on.
    /// That read counts as a full one made up to [`FULL_READ_EVERY`] earlier,
    /// so the inboxes a rollout step fills come due spread over the day; if a
    /// thread failed, the next sweep reads the inbox in full instead.
    pub async fn filled(
        &self,
        link_id: Uuid,
        started: DateTime<Utc>,
        report: &SweepReport,
    ) -> Result<(), Report> {
        let full_read_at = (report.failed == 0).then(|| started - full_read_offset(link_id));
        self.store
            .inbox_filled(link_id, started, full_read_at)
            .await
    }

    /// Forget what was done for `link_ids`, inboxes that left the rollout, so
    /// the sweep leaves them and one that joins again is filled again.
    pub async fn forget_inboxes(&self, link_ids: &[Uuid]) -> Result<(), Report> {
        if link_ids.is_empty() {
            return Ok(());
        }
        self.store.forget_inboxes(link_ids).await
    }

    /// Check up to `limit` stale threads from the last `window` in the inboxes
    /// the backfill has filled, each inbox newest first, and classify those
    /// that need it. Stops at the first sign the classifier is unavailable, or
    /// after a run of rejections. An inbox whose threads can't be read is
    /// counted in [`SweepReport::inboxes_failed`] and the sweep goes on to the
    /// next.
    ///
    /// The inboxes are read from the store each sweep, the longest unread
    /// first, so none is forgotten across a restart; one that left the rollout
    /// drops out here, and one being backfilled is left to the backfill. One
    /// not yet filled is the backfill's too: a rollout step's new inboxes are
    /// filled at the backfill's pace, not read in full by a sweep. Each inbox
    /// is read a page of threads at a time; a thread checked without storing a
    /// classification is recorded as checked, so no read hands it back until
    /// its mail or state changes or its check comes due. `limit` bounds the
    /// checks, not the threads a read rules out.
    ///
    /// Each inbox is read in full about once every [`FULL_READ_EVERY`], and in
    /// between only its threads with mail since its last read that got through
    /// and its signal threads. What each read got through is kept in the store,
    /// so a restart reads no inbox in full before it is due.
    #[tracing::instrument(skip(self), err)]
    pub async fn sweep(&self, window: Duration, limit: i64) -> Result<SweepReport, Report> {
        let started = Utc::now();
        let walk = Walk {
            since: started - window,
            mail_since: None,
            page: STALE_PAGE,
            budget: Some(limit),
            pages: Some(SWEEP_PAGES),
            at_once: 1,
            due_dates: DueDates::Read,
        };
        let mut inboxes: Vec<FocusInboxProgress> = self
            .store
            .inbox_progress()
            .await?
            .into_iter()
            .filter(|state| state.filled_at.is_some())
            .collect();
        inboxes.sort_by_key(|state| state.read_at);

        let mut progress = SweepProgress::default();
        let mut saw_them_all = true;
        let mut swept = HashSet::new();
        for state in inboxes {
            let inbox = &state.inbox;
            let link_id = inbox.link_id;
            if self.backfilling().contains(&link_id) {
                saw_them_all = false;
                swept.insert(link_id);
                continue;
            }
            match self.is_enrolled(&inbox.owner, &inbox.delegates).await {
                Ok(true) => {}
                Ok(false) => continue,
                Err(error) => {
                    tracing::warn!(error = ?error, %link_id, "focus sweep left out an inbox: its rollout is unknown");
                    progress.report.inboxes_unknown += 1;
                    saw_them_all = false;
                    continue;
                }
            }
            progress.report.inboxes += 1;
            swept.insert(link_id);
            let partway = self.reads_partway().remove(&link_id);
            let pages_before = progress.pages;
            let errors = progress.errors;
            let full_due = match (state.read_at, state.full_read_at) {
                (Some(_), Some(full_read_at)) => started - full_read_at >= FULL_READ_EVERY,
                _ => true,
            };
            let in_full = partway.is_some() || full_due;
            // Where the mail a walk of recent mail reads begins: the last read
            // that got through, or when a read in full left partway began if
            // that is earlier, since mail after it may sit above where it
            // stopped; a day back for an inbox never read.
            let read_from = match (&partway, state.read_at) {
                (Some(read), Some(read_at)) => read_at.min(read.began),
                (Some(read), None) => read.began,
                (None, Some(read_at)) => read_at,
                (None, None) => started - FULL_READ_EVERY,
            };
            let recent = Walk {
                mail_since: Some((read_from - REREAD_MARGIN).max(walk.since)),
                ..walk
            };
            let mut recent_read = true;
            let walked = match &partway {
                // A read in full left partway: the recent mail from the top
                // first, so none waits for the read to end, then on from where
                // it stopped. Both share the inbox's pages, half at most to
                // the recent mail, so the read in full always goes on.
                Some(read) => match self
                    .sweep_inbox(
                        link_id,
                        &Walk {
                            pages: walk.pages.map(|pages| pages / 2),
                            ..recent
                        },
                        None,
                        &mut progress,
                    )
                    .await
                {
                    Ok((end @ (WalkEnd::Read | WalkEnd::Partway), _)) => {
                        recent_read = matches!(end, WalkEnd::Read);
                        let read_so_far = progress.pages - pages_before;
                        let rest = Walk {
                            pages: walk.pages.map(|pages| pages.saturating_sub(read_so_far)),
                            ..walk
                        };
                        self.sweep_inbox(link_id, &rest, Some(&read.phases), &mut progress)
                            .await
                    }
                    Ok((end, _)) => Ok((end, Some(read.phases.clone()))),
                    Err(error) => {
                        self.reads_partway().insert(link_id, read.clone());
                        Err(error)
                    }
                },
                None => {
                    let walk = if in_full { &walk } else { &recent };
                    self.sweep_inbox(link_id, walk, None, &mut progress).await
                }
            };
            let began = partway.map_or(started, |read| read.began);
            if std::mem::take(&mut progress.inbox_failed) || walked.is_err() {
                progress.report.inboxes_failed += 1;
            }
            match walked {
                Ok((WalkEnd::Read, _)) => {
                    if in_full {
                        progress.report.inboxes_read_in_full += 1;
                    }
                    // A thread whose check hit an error is read again by the
                    // next sweeps, which start from the read before, for up
                    // to a day: one that always fails can't hold the reads
                    // back further. So is mail a walk of recent mail left.
                    let read_at = if progress.errors > errors || !recent_read {
                        read_from.max(started - FULL_READ_EVERY)
                    } else {
                        started
                    };
                    // Not kept, the next sweep reads from the read before:
                    // more than it needs, never less.
                    if let Err(error) = self
                        .store
                        .inbox_read(link_id, read_at, in_full.then_some(began))
                        .await
                    {
                        tracing::warn!(error = ?error, %link_id, "focus sweep could not record an inbox's read");
                    }
                }
                Ok((WalkEnd::Left, _)) => {}
                Ok((end @ (WalkEnd::Partway | WalkEnd::Stop), left)) => {
                    if in_full && let Some(phases) = left {
                        self.reads_partway()
                            .insert(link_id, ReadPartway { began, phases });
                    }
                    if matches!(end, WalkEnd::Stop) {
                        saw_them_all = false;
                        break;
                    }
                    progress.report.inboxes_read_partway += 1;
                }
                // One inbox that can't be read leaves the others to sweep.
                Err(error) => {
                    tracing::error!(error = ?error, %link_id, "focus sweep left out an inbox: its threads could not be read");
                    saw_them_all = false;
                }
            }
        }

        // A sweep that got through every inbox forgets the reads in full left
        // partway of inboxes it no longer covers; one that stopped short
        // hasn't seen the rest.
        if saw_them_all {
            self.reads_partway()
                .retain(|link_id, _| swept.contains(link_id));
        }
        Ok(progress.report)
    }

    /// Page through one inbox's stale threads as `walk` says until the sweep
    /// has made its budget of checks. The phases are merged newest first in
    /// their own orders, so the budget goes to the newest wherever they are,
    /// and a phase reads a page only when its next thread could be the
    /// newest: never to look further ahead than the checks need, nor more
    /// than [`DRY_PAGES_AHEAD`] pages with nothing to check, nor more than
    /// `walk.pages` pages in all. It starts each phase `from` where an
    /// earlier walk stopped, if given; a walk that stops short, other than on
    /// a failure or a classifier that said to stop, says where each phase
    /// goes on from. A received
    /// thread ranks by its received mail; the owner's reply in it is
    /// classified when it is sent. A page that
    /// can't be read ends its phase and the others go on: the pages before it
    /// are recorded, and the next sweep reads it again. A thread whose check
    /// fails doesn't hold the walk back, or one that always fails would pin
    /// it: the recent walk reads it again while its mail is recent, and the
    /// next read in full from the top does otherwise.
    async fn sweep_inbox(
        &self,
        link_id: Uuid,
        walk: &Walk,
        from: Option<&[PhaseFrom]>,
        progress: &mut SweepProgress,
    ) -> Result<(WalkEnd, Option<Vec<PhaseFrom>>), Report> {
        let from = from.map_or_else(
            || {
                StalePhase::walk(walk.mail_since.is_some())
                    .iter()
                    .map(|&phase| (phase, None))
                    .collect()
            },
            <[PhaseFrom]>::to_vec,
        );
        let mut phases = from
            .into_iter()
            .map(|(phase, after)| PhaseRead {
                query: StaleQuery {
                    link_id,
                    phase,
                    since: walk.since,
                    mail_since: walk.mail_since,
                    after,
                    limit: walk.page,
                    recipients: None,
                },
                handled: after,
                threads: VecDeque::new(),
                more: true,
                dry: 0,
            })
            .collect::<Vec<_>>();
        let page = usize::try_from(walk.page).unwrap_or(1).max(1);
        let mut recipients = None;
        let mut failure = None;
        let mut to_check = Vec::with_capacity(page);
        let pages_before = progress.pages;
        loop {
            // As many as the budget has left, up to a page.
            let room = walk.budget.map_or(page, |budget| {
                usize::try_from(budget - progress.checks).map_or(0, |left| left.min(page))
            });
            let can_read = walk
                .pages
                .is_none_or(|pages| progress.pages - pages_before < pages);
            let next = if to_check.len() < room {
                // A phase that has read dry pages for a while goes last.
                phases
                    .iter_mut()
                    .filter(|phase| can_read || !phase.threads.is_empty())
                    .filter_map(|phase| {
                        let ahead = phase.dry < DRY_PAGES_AHEAD;
                        Some(((ahead, phase.next_at()?), phase))
                    })
                    .max_by_key(|(rank, _)| *rank)
                    .map(|(_, phase)| phase)
            } else {
                None
            };
            // A phase gone dry reads on only once the threads ready are checked.
            if let Some(phase) = next.filter(|phase| {
                to_check.is_empty() || phase.dry < DRY_PAGES_AHEAD || !phase.threads.is_empty()
            }) {
                if let Some(head) = phase.threads.pop_front() {
                    phase.handled = Some(StaleCursor {
                        at: head.at,
                        thread_id: head.thread.thread_id,
                    });
                    to_check.push(head.thread);
                    continue;
                }
                // Nothing read yet could come before this phase's next page.
                phase.query.recipients = recipients.take();
                progress.pages += 1;
                match self.store.stale_threads(&phase.query).await {
                    Ok(read) => {
                        recipients = read.recipients.or(phase.query.recipients.take());
                        progress.report.ruled_out += read.ruled_out;
                        progress.report.candidates += read.threads.len();
                        phase.dry = if read.threads.is_empty() {
                            phase.dry + 1
                        } else {
                            0
                        };
                        phase.threads.extend(read.threads);
                        phase.more = read.next.is_some();
                        phase.query.after = read.next;
                    }
                    Err(error) => {
                        recipients = phase.query.recipients.take();
                        failure.get_or_insert(error);
                        phase.more = false;
                    }
                }
                continue;
            }
            let end = if to_check.is_empty() {
                // Every phase read, out of budget, or out of pages.
                if !phases.iter().any(|phase| phase.next_at().is_some()) {
                    break;
                }
                if room == 0 {
                    WalkEnd::Stop
                } else {
                    WalkEnd::Partway
                }
            } else {
                self.check_page(link_id, walk, std::mem::take(&mut to_check), progress)
                    .await
            };
            if !matches!(end, WalkEnd::Read) {
                // Threads handed to the classifier and not checked, or a
                // phase that failed, are read again from the top instead.
                let left = (failure.is_none() && !progress.report.stopped_early)
                    .then(|| phases.iter().filter_map(PhaseRead::left).collect());
                // Stopping here still counts a phase that failed; an inbox
                // that left the rollout has nothing to count.
                if let Some(error) = failure.take()
                    && !matches!(end, WalkEnd::Left)
                {
                    tracing::error!(error = ?error, %link_id, "focus sweep left part of an inbox: its threads could not be read");
                    progress.inbox_failed = true;
                }
                return Ok((end, left));
            }
        }
        match failure {
            Some(error) => Err(error),
            None => Ok((WalkEnd::Read, None)),
        }
    }

    /// Check one page's stale threads, `walk.at_once` at a time, within the
    /// sweep's budget.
    async fn check_page(
        &self,
        link_id: Uuid,
        walk: &Walk,
        threads: Vec<StaleThread>,
        progress: &mut SweepProgress,
    ) -> WalkEnd {
        let mut to_check = Vec::with_capacity(threads.len());
        let mut out_of_budget = false;
        for StaleThread {
            thread_id,
            latest_at,
        } in threads
        {
            if walk.budget.is_some_and(|budget| progress.checks >= budget) {
                out_of_budget = true;
                break;
            }
            progress.checks += 1;
            to_check.push((thread_id, latest_at));
        }

        // Once one result says stop, the threads not yet started stay for
        // a later sweep; those already at the classifier finish. Once a
        // thread finds the inbox out of the rollout, so do the rest of it.
        let stop = AtomicBool::new(false);
        let left = AtomicBool::new(false);
        let mut outcomes = stream::iter(to_check)
            .map(|(thread_id, latest_at)| {
                let stop = &stop;
                let left = &left;
                async move {
                    if stop.load(Ordering::Relaxed) || left.load(Ordering::Relaxed) {
                        return (thread_id, None);
                    }
                    (
                        thread_id,
                        Some(
                            self.classify(
                                thread_id,
                                walk.due_dates.reads(latest_at),
                                ClassifierLane::Background,
                            )
                            .await,
                        ),
                    )
                }
            })
            .buffer_unordered(walk.at_once);
        while let Some((thread_id, outcome)) = outcomes.next().await {
            let Some(outcome) = outcome else {
                progress.checks -= 1;
                continue;
            };
            if !matches!(outcome, Ok(ClassifyOutcome::Rejected)) {
                progress.rejections_in_a_row = 0;
            }
            let report = &mut progress.report;
            match outcome {
                Ok(ClassifyOutcome::Classified(_)) => report.classified += 1,
                Ok(ClassifyOutcome::Redecided(_)) => report.redecided += 1,
                Ok(ClassifyOutcome::Unavailable) => {
                    report.failed += 1;
                    report.stopped_early = true;
                    stop.store(true, Ordering::Relaxed);
                }
                Ok(ClassifyOutcome::Rejected) => {
                    report.failed += 1;
                    progress.rejections_in_a_row += 1;
                    if progress.rejections_in_a_row >= MAX_REJECTIONS_IN_A_ROW
                        && !stop.swap(true, Ordering::Relaxed)
                    {
                        tracing::warn!(
                            rejections_in_a_row = progress.rejections_in_a_row,
                            "focus sweep stopped: the classifier rejects every thread"
                        );
                        report.stopped_early = true;
                    }
                }
                // The answer depends on who reads the inbox, not on its mail,
                // so nothing is recorded: the thread is checked again once the
                // inbox is back in the rollout.
                Ok(ClassifyOutcome::NotEnabled) => {
                    report.skipped += 1;
                    if !left.swap(true, Ordering::Relaxed) {
                        report.inboxes_left += 1;
                    }
                }
                Ok(_) => report.skipped += 1,
                Err(error) => {
                    tracing::warn!(error = ?error, %thread_id, %link_id, "focus sweep could not classify a thread");
                    report.failed += 1;
                    progress.errors += 1;
                }
            }
        }
        if progress.report.stopped_early || out_of_budget {
            WalkEnd::Stop
        } else if left.load(Ordering::Relaxed) {
            WalkEnd::Left
        } else {
            WalkEnd::Read
        }
    }

    /// The owner of inbox `link_id` wrote to `recipients`, in thread
    /// `sent_in`: threads from them that a check ruled out can now be from a
    /// recent contact, so their checks are made due and the next sweep that
    /// covers them reads them again. Returns how many. Only for an inbox in
    /// the rollout, as the sent thread's inbox says now, so a worker that has
    /// just started misses no write.
    #[tracing::instrument(
        name = "email_focus.owner_wrote",
        skip(self, recipients),
        err,
        fields(recipients = recipients.len(), rechecked = Empty)
    )]
    pub async fn owner_wrote(
        &self,
        sent_in: Uuid,
        link_id: Uuid,
        recipients: &[String],
    ) -> Result<usize, Report> {
        let mut senders = recipients
            .iter()
            .map(|recipient| recipient.trim().to_lowercase())
            .filter(|recipient| !recipient.is_empty())
            .collect::<Vec<_>>();
        senders.sort_unstable();
        senders.dedup();
        senders.truncate(MAX_RECHECK_SENDERS);
        if senders.is_empty() {
            return Ok(0);
        }
        let Some(inbox) = self.store.thread_inbox(sent_in).await? else {
            return Ok(0);
        };
        if inbox.link_id != link_id || !self.is_enrolled(&inbox.owner, &inbox.delegates).await? {
            return Ok(0);
        }
        // As far back as the Focus list can read.
        let since = Utc::now() - Duration::days(i64::from(MAX_WINDOW_DAYS));
        let threads = self.store.recheck_senders(link_id, &senders, since).await?;
        tracing::Span::current().record("rechecked", threads.len());
        Ok(threads.len())
    }
}

/// What a check records about a thread, as read before its mail.
#[derive(Clone, Copy)]
struct Checked {
    thread_id: Uuid,
    latest_at: DateTime<Utc>,
    is_signal: bool,
    inbox_visible: bool,
    read_at: DateTime<Utc>,
}

impl Checked {
    /// `None` for a thread with no mail, which no stale read returns.
    fn of(inbox: &FocusInbox) -> Option<Self> {
        Some(Self {
            thread_id: inbox.thread_id,
            latest_at: inbox.latest_at?,
            is_signal: inbox.is_signal,
            inbox_visible: inbox.inbox_visible,
            read_at: inbox.read_at,
        })
    }
}

/// Put why a thread landed where it did on the classification's span.
fn record_verdict(verdict: &FocusVerdict, redecided: bool) {
    let span = tracing::Span::current();
    span.record("is_focus", verdict.is_focus);
    span.record("pinned", verdict.pinned);
    span.record("calendar_held", verdict.calendar_hold_until.is_some());
    span.record("awaiting_reply", verdict.awaiting_reply);
    span.record("category", tracing::field::display(verdict.category));
    span.record("importance", verdict.importance);
    span.record("importance_rate", verdict.importance_rate);
    span.record("redecided", redecided);
}

/// The latest time a thread's waiting can have started and still count now.
fn waiting_before(now: DateTime<Utc>) -> DateTime<Utc> {
    now - Duration::days(FOLLOW_UP_AFTER_DAYS)
}

/// Reads the Focus view needs.
pub struct FocusQueries<S> {
    store: S,
}

impl<S: FocusStore> FocusQueries<S> {
    /// Read Focus from `store`.
    pub fn new(store: S) -> Self {
        Self { store }
    }

    /// The owner's Focus threads still in the inbox with mail in the last
    /// `window_days` (at most 90), newest first by latest message time in
    /// either direction, so the limit keeps the newest threads.
    pub async fn focus_thread_ids(
        &self,
        owner: &MacroUserIdStr<'static>,
        window_days: u16,
    ) -> Result<Vec<Uuid>, Report> {
        let days = window_days.clamp(1, MAX_WINDOW_DAYS);
        let now = Utc::now();
        self.store
            .focus_thread_ids(
                owner,
                now - Duration::days(i64::from(days)),
                waiting_before(now),
                now,
                MAX_FOCUS_THREADS,
            )
            .await
    }

    /// Classifications of the owner's threads among `thread_ids`, as they stand
    /// now.
    pub async fn focus_for_threads(
        &self,
        owner: &MacroUserIdStr<'static>,
        thread_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, ThreadFocus>, Report> {
        if thread_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let now = Utc::now();
        self.store
            .focus_for_threads(owner, thread_ids, waiting_before(now), now)
            .await
    }
}

#[cfg(test)]
mod test;
