//! Capabilities the Focus service needs from the outside.

use std::{collections::HashMap, future::Future};

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use serde_json::Value;
use uuid::Uuid;

use super::models::{
    DueDateInput, FocusCheck, FocusInbox, FocusInboxOwner, FocusInboxProgress, FocusMail,
    FocusRecord, StalePage, StaleQuery, StaleThread, ThreadDates, ThreadFocus,
};

/// Focus storage and the thread reads classification needs.
pub trait FocusStore: Send + Sync + 'static {
    /// Where a thread lives, who its inbox is linked to and how it stands, or
    /// `None` when it no longer exists. A single-row read: every email event
    /// starts here.
    fn thread_inbox(
        &self,
        thread_id: Uuid,
    ) -> impl Future<Output = Result<Option<FocusInbox>, Report>> + Send;

    /// A thread's messages and the owner's sent mail to its senders.
    fn thread_mail(
        &self,
        inbox: &FocusInbox,
    ) -> impl Future<Output = Result<FocusMail, Report>> + Send;

    /// Store a thread's classification unless one of a later message is
    /// already stored. Returns whether it was stored.
    fn save(&self, record: &FocusRecord) -> impl Future<Output = Result<bool, Report>> + Send;

    /// One page of the inbox's threads in `query`'s phase and window, after
    /// its cursor, each checked against its stored classification and its
    /// last check. Threads whose mail can't put them in Focus are recorded as
    /// checked by the same read; the rest of the stale ones are returned for
    /// the service to check. Each page stands alone: a page that fails leaves
    /// the pages before it done. A recorded check hides its thread until the
    /// thread's mail, signal or inbox state changes, the rule version is
    /// bumped, or the check expires, so a non-mail path into Focus must expire
    /// the thread's check (`email_thread_focus_checks`).
    fn stale_threads(
        &self,
        query: &StaleQuery,
    ) -> impl Future<Output = Result<StalePage, Report>> + Send;

    /// Record that a thread was checked at its latest mail without storing a
    /// classification, unless its check was written or made due after the
    /// thread was read (`check.read_at`): an owner's write since then wins.
    fn record_check(&self, check: &FocusCheck) -> impl Future<Output = Result<(), Report>> + Send;

    /// Make due the checks that ruled out threads of inbox `link_id` with mail
    /// from `senders` (lowercased addresses), checked at mail since `since`,
    /// so stale reads take them again: the owner just wrote to them, which can
    /// make them recent contacts. Returns those threads, latest mail first. Reads a
    /// bounded number of each sender's messages, in no order: a sender with
    /// more is bulk mail, which a note from the owner doesn't put in Focus.
    /// Only checks that exist are made due: a stale read that began before the
    /// owner's mail was stored and records its first check of a thread after
    /// this ran leaves that check until it expires.
    fn recheck_senders(
        &self,
        link_id: Uuid,
        senders: &[String],
        since: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<StaleThread>, Report>> + Send;

    /// Every inbox the worker has started to fill, with its owner, the users it
    /// is linked to and how far the worker got.
    fn inbox_progress(
        &self,
    ) -> impl Future<Output = Result<Vec<FocusInboxProgress>, Report>> + Send;

    /// Record that the backfill filled the top of inbox `link_id`'s Focus tab
    /// at `at`.
    fn inbox_top_filled(
        &self,
        link_id: Uuid,
        at: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Report>> + Send;

    /// Record that the backfill read inbox `link_id`'s whole window, starting
    /// at `at`, counting it as read in full at `full_read_at`, or due for a
    /// full read when `None`.
    fn inbox_filled(
        &self,
        link_id: Uuid,
        at: DateTime<Utc>,
        full_read_at: Option<DateTime<Utc>>,
    ) -> impl Future<Output = Result<(), Report>> + Send;

    /// Record that a sweep's read of filled inbox `link_id`, begun at
    /// `read_at`, got through; `full_read_at` when it read every stale thread.
    /// Does nothing for an inbox the worker has forgotten.
    fn inbox_read(
        &self,
        link_id: Uuid,
        read_at: DateTime<Utc>,
        full_read_at: Option<DateTime<Utc>>,
    ) -> impl Future<Output = Result<(), Report>> + Send;

    /// Forget what the worker did for `link_ids`, inboxes that left the
    /// rollout: one that joins again is filled again.
    fn forget_inboxes(&self, link_ids: &[Uuid]) -> impl Future<Output = Result<(), Report>> + Send;

    /// Every inbox whose mail is syncing, with its owner and the users it is
    /// linked to: where a person who joins the rollout is found before any mail
    /// of theirs arrives.
    fn syncing_inboxes(&self) -> impl Future<Output = Result<Vec<FocusInboxOwner>, Report>> + Send;

    /// The owner's Focus threads still in the inbox with mail since `since`,
    /// newest first by latest message time, in either direction. The owner's own
    /// latest message takes a thread out; one awaiting a reply comes back once
    /// that message is at or before `waiting_before`, or once its due day has
    /// begun at `now`. Threads a calendar change still holds at `now` count, and
    /// none counts once the event its classified mail is about is over at `now`.
    fn focus_thread_ids(
        &self,
        owner: &MacroUserIdStr<'static>,
        since: DateTime<Utc>,
        waiting_before: DateTime<Utc>,
        now: DateTime<Utc>,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<Uuid>, Report>> + Send;

    /// Classifications of the owner's threads among `thread_ids`, as they stand
    /// at `now`, by the same tests as `focus_thread_ids`: who wrote last settles
    /// the labels, a thread back after the wait or on its due day needs a follow-up,
    /// one a calendar change still holds is in Focus as Calendar, one whose event is
    /// over is out, and importance has moved at its stored rate since the
    /// classified message, until newer mail stops it.
    fn focus_for_threads(
        &self,
        owner: &MacroUserIdStr<'static>,
        thread_ids: &[Uuid],
        waiting_before: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<HashMap<Uuid, ThreadFocus>, Report>> + Send;
}

/// What the system holds about the owner: a short description Jev reads as
/// context, and the time zone their days run in.
pub trait ProfileSource: Send + Sync + 'static {
    /// The owner's stored profile, or `None` when there isn't one. Never
    /// generates a profile.
    fn profile(
        &self,
        owner: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Option<String>, Report>> + Send;

    /// The IANA name of the owner's time zone, or `None` when none is stored.
    fn time_zone(
        &self,
        owner: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Option<String>, Report>> + Send;
}

/// Who is in the Focus rollout. The worker counts someone in only while they
/// use Macro (`email_focus_worker`'s `ActiveEnrollment`), so nobody away
/// has mail classified, backfilled or swept.
pub trait FocusEnrollment: Send + Sync + 'static {
    /// Whether `user` is in the rollout, which classifies every inbox whose
    /// Focus tab they see: their own and those linked to them. An error leaves
    /// the answer unknown, and nothing is classified on it until it is known.
    fn is_enrolled(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<bool, Report>> + Send;
}

/// Tells the people reading an inbox that its Focus changed.
pub trait FocusNotifier: Send + Sync + 'static {
    /// A classification was stored for a thread in `link_id`, an inbox `owner`
    /// holds. Returns at once: delivery is best effort and never holds up or
    /// fails a classification.
    fn focus_changed(&self, owner: &MacroUserIdStr<'static>, link_id: Uuid);
}

/// Why the classifier gave no answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FocusClassifierError {
    /// A timeout, rate limit or outage; the sweep will try again.
    #[error("the classifier is temporarily unavailable")]
    Unavailable,
    /// The classifier refused the request or answered unusably.
    #[error("the classifier rejected the request")]
    Rejected,
}

/// Which work a classification is for, so the classifier can pace it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassifierLane {
    /// Mail that just arrived: answered at once, ahead of everything else.
    Live,
    /// A backfill or sweep working through an inbox's older mail: waits its
    /// turn so it neither crowds out live mail nor overruns the model's rate
    /// limits.
    Background,
}

/// Yes/no answers about a thread, metered against its owner.
pub trait FocusClassifier: Send + Sync + 'static {
    /// The probability of "yes" for each question, in question order.
    fn answer(
        &self,
        owner: &MacroUserIdStr<'static>,
        thread_id: Uuid,
        input: &Value,
        questions: &[&'static str],
        lane: ClassifierLane,
    ) -> impl Future<Output = Result<Vec<f32>, FocusClassifierError>> + Send;

    /// Model identifier stored with each classification.
    fn model(&self) -> &'static str;
}

/// Reads the days a thread's mail names, metered against its owner.
pub trait DueDateExtractor: Send + Sync + 'static {
    /// The day the thread is due, when its mail names an open deadline, and the
    /// day of the meeting it is about, in one read. Errors carry no mail text.
    fn dates(
        &self,
        owner: &MacroUserIdStr<'static>,
        thread_id: Uuid,
        input: &DueDateInput,
    ) -> impl Future<Output = Result<ThreadDates, Report>> + Send;
}
