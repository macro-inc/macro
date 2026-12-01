//! What the screen service needs from storage and from the guest.

use std::collections::HashSet;
use std::future::Future;
use std::time::Duration;

use chrono::{DateTime, Utc};
use computer_id::ComputerId;
use harness_id::HarnessId;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::models::{
    Access, AgentNotPaused, DriveEnd, DriveId, EndReason, Lease, Mode, NoticeClaim, OwedThaw,
    Paused, PendingNotice, Person, RedeemedTicket, Release, ScreenGrant, SessionId, TakeOver,
    ThawFailed, ThawSettled, Thawed,
};

/// The SHA-256 of a ticket secret: all storage ever sees of it.
pub type TicketHash = [u8; 32];

/// Tickets, audit rows, driver leases and agent notices. Lease changes
/// notify [`LeaseChanges`] listeners when their transaction commits.
pub trait ScreenRepo: Send + Sync + 'static {
    /// Storage failure.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Store a ticket for `grant` until `expires_at`.
    fn insert_ticket(
        &self,
        hash: TicketHash,
        grant: &ScreenGrant,
        traceparent: Option<&str>,
        expires_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Use up a ticket: its grant if it exists and has not expired, and it
    /// never works again either way.
    fn redeem_ticket(
        &self,
        hash: TicketHash,
    ) -> impl Future<Output = Result<Option<RedeemedTicket>, Self::Err>> + Send;

    /// Open the audit row of a socket.
    fn start_session(
        &self,
        id: SessionId,
        grant: &ScreenGrant,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Close the audit row of a socket. Closing it twice keeps the first.
    fn end_session(
        &self,
        id: SessionId,
        reason: EndReason,
        bytes_to_viewer: u64,
        bytes_from_viewer: u64,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Make `session` the driver of `grant`'s computer until `ttl` from now,
    /// unless another user holds a live lease. The same user taking over
    /// again (from another tab) moves the lease to the new socket. Records a
    /// take-over notice for the agent when the lease is new.
    fn take_over(
        &self,
        grant: &ScreenGrant,
        session: SessionId,
        driver_name: Option<String>,
        ttl: Duration,
    ) -> impl Future<Output = Result<TakeOver, Self::Err>> + Send;

    /// Push the lease's expiry to `ttl` from now, if `session` drives.
    fn renew(
        &self,
        computer: ComputerId,
        session: SessionId,
        ttl: Duration,
    ) -> impl Future<Output = Result<Option<Lease>, Self::Err>> + Send;

    /// Let the lease go as `release` says: a hand-back by the socket that
    /// drives, or a lapse once it has expired. Records the hand-back notice.
    /// `None` when there was nothing to release.
    fn release(
        &self,
        computer: ComputerId,
        release: Release,
    ) -> impl Future<Output = Result<Option<Lease>, Self::Err>> + Send;

    /// Record that `computer`'s drive that started at `started_at` pauses
    /// only the agent's computer use (it isn't frozen). `None` when that
    /// drive is no longer the lease.
    fn pauses_computer_use(
        &self,
        computer: ComputerId,
        started_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<Lease>, Self::Err>> + Send;

    /// The computer's lease, expired or not.
    fn lease(
        &self,
        computer: ComputerId,
    ) -> impl Future<Output = Result<Option<Lease>, Self::Err>> + Send;

    /// The lease on the computer that runs `agent`, expired or not.
    fn agent_lease(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<Lease>, Self::Err>> + Send;

    /// End `computer`'s socket rows not seen within `fresh` as
    /// [`EndReason::Lost`], at the time they were last seen.
    fn end_lost_sessions(
        &self,
        computer: ComputerId,
        fresh: Duration,
    ) -> impl Future<Output = Result<u64, Self::Err>> + Send;

    /// Mark an open socket as still there; false when its row was ended
    /// (as lost, by another socket that found it stale).
    fn touch_session(&self, id: SessionId) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Which of `computers` someone watches (an open socket seen within
    /// `fresh`) or drives (a live lease).
    fn computers_in_use(
        &self,
        computers: &[ComputerId],
        fresh: Duration,
    ) -> impl Future<Output = Result<Vec<ComputerId>, Self::Err>> + Send;

    /// How many sockets seen within `fresh` are open on `computer`: `user`'s
    /// and everyone's.
    fn open_sockets(
        &self,
        computer: ComputerId,
        user: &MacroUserIdStr<'_>,
        fresh: Duration,
    ) -> impl Future<Output = Result<(u32, u32), Self::Err>> + Send;

    /// Claim the agent's notices not yet delivered for `claim_for`, oldest
    /// first, at most a few, none older than `kept`. Notices another request
    /// claimed are not returned until that claim runs out, so two requests
    /// never carry the same notice.
    fn claim_notices(
        &self,
        agent: &MacroUserIdStr<'_>,
        kept: Duration,
        claim_for: Duration,
    ) -> impl Future<Output = Result<Vec<PendingNotice>, Self::Err>> + Send;

    /// Computers whose lease lapsed, at most a few hundred.
    fn lapsed_leases(&self) -> impl Future<Output = Result<Vec<ComputerId>, Self::Err>> + Send;

    /// Ended drives whose thaw isn't settled, the least recently tried
    /// first, at most a few hundred: a backlog that never settles rotates
    /// behind new rows rather than starving them.
    fn owed_thaws(&self) -> impl Future<Output = Result<Vec<OwedThaw>, Self::Err>> + Send;

    /// Settle this drive's thaw.
    fn settle_thaw(
        &self,
        row: Uuid,
        settled: ThawSettled,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// A thaw of this drive was tried and didn't settle: `failed` when the
    /// computer ran and the guest didn't thaw; otherwise the computer slept,
    /// which starts the failures over (the guest's timer stops while it
    /// sleeps, so only failures while it runs count towards it).
    fn thaw_tried(
        &self,
        row: Uuid,
        failed: bool,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// How the drive of `computer` that started at `started_at` ended, if it
    /// has.
    fn drive_end(
        &self,
        computer: ComputerId,
        started_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<DriveEnd>, Self::Err>> + Send;

    /// Forget notices that reached the agent.
    fn delete_notices(
        &self,
        claims: &[NoticeClaim],
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Give claimed notices back: the request carrying them failed. A
    /// notice claimed again since, after these claims ran out, keeps its
    /// new claim.
    fn unclaim_notices(
        &self,
        claims: &[NoticeClaim],
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// Who may use a harness's screen: the harness's permissions and the
/// computer rollout, and which agent its computer runs.
pub trait ScreenAccess: Send + Sync + 'static {
    /// Lookup failure.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Whether the computer rollout admits `user`.
    fn rollout(&self, user: &MacroUserIdStr<'static>) -> impl Future<Output = bool> + Send;

    /// Whether `user` may use `harness`'s screen in `mode`.
    fn authorize(
        &self,
        user: &MacroUserIdStr<'static>,
        harness: HarnessId,
        mode: Mode,
    ) -> impl Future<Output = Result<Access, Self::Err>> + Send;

    /// The agent teammate `computer` runs, if any.
    fn agent_of(
        &self,
        computer: ComputerId,
    ) -> impl Future<Output = Result<Option<MacroUserIdStr<'static>>, Self::Err>> + Send;
}

/// What the screen needs to know about people, from the crate that owns
/// their accounts.
pub trait People: Send + Sync + 'static {
    /// Lookup failure.
    type Err: std::error::Error + Send + Sync + 'static;

    /// `user`'s name and kind; `None` when there is no such account.
    fn person(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<Person>, Self::Err>> + Send;
}

/// Tells the guest who drives, through files the agent reads: its runtime
/// refuses desktop and browser steps while a person drives and reacts to the
/// take-over and hand-back. An agent too old to (no `screen-gate`) is
/// frozen instead. Apart from a take-over, best effort and quick: a computer
/// that can't be reached is logged, never an error.
pub trait DriverSignal: Send + Sync + 'static {
    /// A person drives `lease`'s computer now: before this returns, the
    /// agent on it is told (and pauses its computer use), or, if it can't
    /// be, is frozen for that drive; [`AgentNotPaused`] says neither took. A
    /// computer with no agent running has nothing to pause. A frozen agent
    /// is thawed by the guest on its own unless [`Self::renewed`] keeps it.
    fn driving(&self, lease: &Lease)
    -> impl Future<Output = Result<Paused, AgentNotPaused>> + Send;

    /// The drive goes on: keep a frozen agent frozen (off the caller's path).
    fn renewed(&self, lease: &Lease) -> impl Future<Output = ()> + Send;

    /// `lease`'s drive ended, with the driver's hand-back `note` if they
    /// left one: tell the agent and thaw it, off the caller's path. A thaw
    /// for a drive a newer one superseded leaves the newer freeze alone.
    fn released(&self, lease: &Lease, note: Option<String>) -> impl Future<Output = ()> + Send;

    /// Which of `computers` run now (a sleeping one is never exec'd into).
    fn running(
        &self,
        computers: &[ComputerId],
    ) -> impl Future<Output = Result<HashSet<ComputerId>, ThawFailed>> + Send;

    /// Thaw the agent for `drive` now, on a computer that runs, and say how
    /// it came out.
    fn thaw(
        &self,
        computer: ComputerId,
        drive: &DriveId,
    ) -> impl Future<Output = Result<Thawed, ThawFailed>> + Send;
}

/// Which computers' leases changed, on every replica.
pub trait LeaseChanges: Send + Sync + 'static {
    /// Every change from now on. A lagging receiver re-reads what it waits
    /// on.
    fn subscribe(&self) -> tokio::sync::broadcast::Receiver<ComputerId>;
}
