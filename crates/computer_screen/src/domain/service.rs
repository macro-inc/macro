//! Tickets, the driver lease and the agent hold.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::Utc;
use computer_id::ComputerId;
use macro_user_id::user_id::MacroUserIdStr;
use sha2::{Digest as _, Sha256};
use tokio::sync::broadcast;
use uuid::Uuid;

use super::models::{
    Access, Caller, DriveEnd, DriveId, EndReason, HandBackReason, IssuedTicket, Lease, Mode,
    NoticeClaim, PendingNotice, RedeemedTicket, Release, ScreenGrant, SessionId, TakeOver,
    ThawFailed, ThawSettled, Thawed, TicketRequest, TicketSecret, WaitedNotices,
};
use super::ports::{DriverSignal, LeaseChanges, People, ScreenAccess, ScreenRepo, TicketHash};

#[cfg(test)]
mod test;

/// How long a ticket works.
pub const TICKET_TTL: Duration = Duration::from_secs(60);
/// How long a lease holds without input, and how long it outlives its
/// closed socket.
pub const LEASE_TTL: Duration = Duration::from_secs(120);
/// How often a held agent re-reads its lease even without a change, in case
/// a notification was lost.
pub const HOLD_RECHECK: Duration = Duration::from_secs(30);
/// How often an open socket says it is still there.
pub const SESSION_TOUCH_EVERY: Duration = Duration::from_secs(30);
/// How long a socket counts as open without saying so: a few missed
/// touches, after which a row a crashed process left open stops counting.
pub const SESSION_FRESH_FOR: Duration = Duration::from_secs(120);
/// How long an undelivered notice is kept for its agent: an agent that
/// makes no brain request for a day (its computer released, say) never
/// hears it.
pub const NOTICE_KEPT_FOR: Duration = Duration::from_secs(24 * 60 * 60);
/// How often each replica runs [`ScreenService::reap`].
pub const REAP_EVERY: Duration = Duration::from_secs(60);
/// Thaws that fail while a computer runs before the harness stops: one a
/// round, and only once the first of them is older than [`GUEST_TIMER`] and
/// a margin: by then the guest's own timer has thawed the agent.
pub const THAW_FAILURES_BEFORE_DEAD_MAN: u32 = 5;
/// How long the guest's timer lets a freeze outlive its last renewal
/// (`nix/macro-box/files/macro-agent-pause`).
pub const GUEST_TIMER: Duration = Duration::from_secs(180);
/// How old an owed thaw gets before it stops mattering: a computer asleep
/// that long thaws its agent on resume, by its own timer.
pub const OWED_THAW_EXPIRES: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// How long a brain request holds the notices it carries: past a long
/// streamed turn, so only a crash leaves them for the next one.
pub const NOTICE_CLAIMED_FOR: Duration = Duration::from_secs(15 * 60);
/// Sockets one person may hold open on one computer (a few tabs).
pub const MAX_SOCKETS_PER_VIEWER: u32 = 4;
/// Sockets open on one computer: each costs the guest an RFB client.
pub const MAX_SOCKETS_PER_COMPUTER: u32 = 16;
/// Tickets one person may get per [`TICKET_WINDOW`], on each replica.
pub const MAX_TICKETS_PER_WINDOW: u32 = 30;
/// The window [`MAX_TICKETS_PER_WINDOW`] counts in.
pub const TICKET_WINDOW: Duration = Duration::from_secs(60);

/// Why a screen operation failed.
#[derive(Debug, thiserror::Error)]
pub enum ScreenError {
    /// A take-over on a view-only ticket.
    #[error("this ticket may only watch")]
    DriveNotAllowed,
    /// A program asked: only a person watches or drives a computer.
    #[error("a program cannot watch or drive a computer's screen")]
    ProgramRefused,
    /// An agent teammate's account asked.
    #[error("an agent cannot watch or drive a computer's screen")]
    AgentRefused,
    /// The computer rollout doesn't admit the caller.
    #[error("Macro computers are not enabled for this user")]
    RolloutDisabled,
    /// The caller may not use this harness's screen.
    #[error("you cannot do that on this computer")]
    NoAccess,
    /// No such harness.
    #[error("no such runtime")]
    NotFound,
    /// The harness is not a Macro computer's.
    #[error("this runtime is not a Macro computer")]
    NotAComputer,
    /// Too many tickets in a short time.
    #[error("too many screen tickets; try again in a minute")]
    TooManyTickets,
    /// Too many sockets open on the computer, or by this person on it.
    #[error("too many screens are open on this computer")]
    TooManySockets,
    /// The agent on the computer couldn't be paused, so nobody may take it
    /// over now: it would fight the person for the pointer.
    #[error("the agent on this computer couldn't be paused, so it can't be taken over right now")]
    AgentNotPausable,
    /// Storage or a lookup failed.
    #[error("screen storage failed")]
    Internal(rootcause::Report),
}

impl ScreenError {
    fn internal(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Internal(rootcause::Report::new(error).into_dynamic())
    }
}

/// How a held brain request came out of the hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// Nobody drove the agent's computer; it went straight through.
    Free,
    /// It waited for a hand-back.
    Released {
        /// How long it waited.
        waited: Duration,
    },
    /// Someone still drives after the bound.
    TimedOut,
}

/// The screen service over its storage, the guest signal, lease changes,
/// who may use a screen, and who people are.
pub struct ScreenService<Repo, Signal, Changes, Gate, Directory> {
    repo: Repo,
    signal: Signal,
    changes: Changes,
    gate: Gate,
    directory: Directory,
    tickets: TicketLimiter,
}

impl<Repo, Signal, Changes, Gate, Directory> ScreenService<Repo, Signal, Changes, Gate, Directory>
where
    Repo: ScreenRepo,
    Signal: DriverSignal,
    Changes: LeaseChanges,
    Gate: ScreenAccess,
    Directory: People,
{
    /// Build the service.
    pub fn new(
        repo: Repo,
        signal: Signal,
        changes: Changes,
        gate: Gate,
        directory: Directory,
    ) -> Self {
        Self {
            repo,
            signal,
            changes,
            gate,
            directory,
            tickets: TicketLimiter::default(),
        }
    }

    /// Issue a single-use ticket, if the person who asks may watch (or
    /// drive) the harness's computer. Programs and agent accounts never
    /// may: a screen is a person's view of an agent's computer.
    #[tracing::instrument(skip_all, fields(harness.id = %request.harness_id, computer.id = tracing::field::Empty, screen.mode = %request.mode), err)]
    pub async fn issue_ticket(
        &self,
        request: TicketRequest,
        traceparent: Option<&str>,
    ) -> Result<IssuedTicket, ScreenError> {
        if request.caller == Caller::Program {
            return Err(ScreenError::ProgramRefused);
        }
        if !self.gate.rollout(&request.user_id).await {
            return Err(ScreenError::RolloutDisabled);
        }
        let person = self
            .directory
            .person(&request.user_id)
            .await
            .map_err(ScreenError::internal)?;
        match person {
            None => return Err(ScreenError::NoAccess),
            Some(person) if person.is_agent => return Err(ScreenError::AgentRefused),
            Some(_) => {}
        }
        let computer_id = self
            .access(&request.user_id, request.harness_id, request.mode)
            .await?;
        tracing::Span::current().record("computer.id", tracing::field::display(computer_id));
        if !self
            .tickets
            .admit(&request.user_id, tokio::time::Instant::now())
        {
            return Err(ScreenError::TooManyTickets);
        }
        let agent_user_id = self
            .gate
            .agent_of(computer_id)
            .await
            .map_err(ScreenError::internal)?;
        let grant = ScreenGrant {
            harness_id: request.harness_id,
            computer_id,
            agent_user_id,
            user_id: request.user_id,
            transport: request.transport,
            surface: request.surface,
            mode: request.mode,
        };

        let secret = TicketSecret::new(URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>()));
        let expires_at = Utc::now() + TICKET_TTL;
        self.repo
            .insert_ticket(ticket_hash(&secret), &grant, traceparent, expires_at)
            .await
            .map_err(ScreenError::internal)?;
        Ok(IssuedTicket { secret, expires_at })
    }

    /// Whether `grant`'s holder may still use the screen as their ticket
    /// allowed: the rollout and the harness's permissions, again.
    pub async fn reauthorize(&self, grant: &ScreenGrant) -> Result<bool, ScreenError> {
        if !self.gate.rollout(&grant.user_id).await {
            return Ok(false);
        }
        match self
            .access(&grant.user_id, grant.harness_id, grant.mode)
            .await
        {
            Ok(computer) => Ok(computer == grant.computer_id),
            Err(ScreenError::Internal(report)) => Err(ScreenError::Internal(report)),
            Err(_) => Ok(false),
        }
    }

    async fn access(
        &self,
        user: &MacroUserIdStr<'static>,
        harness: harness_id::HarnessId,
        mode: Mode,
    ) -> Result<ComputerId, ScreenError> {
        match self
            .gate
            .authorize(user, harness, mode)
            .await
            .map_err(ScreenError::internal)?
        {
            Access::Granted(computer) => Ok(computer),
            Access::Denied => Err(ScreenError::NoAccess),
            Access::NotFound => Err(ScreenError::NotFound),
            Access::NotAComputer => Err(ScreenError::NotAComputer),
        }
    }

    /// The grant behind a presented ticket, used up; `None` when it is
    /// unknown, used or expired.
    pub async fn redeem(
        &self,
        secret: &TicketSecret,
    ) -> Result<Option<RedeemedTicket>, ScreenError> {
        self.repo
            .redeem_ticket(ticket_hash(secret))
            .await
            .map_err(ScreenError::internal)
    }

    /// Open the audit row of a new socket, unless this person already has
    /// [`MAX_SOCKETS_PER_VIEWER`] open on the computer, or (for a watching
    /// socket) the computer [`MAX_SOCKETS_PER_COMPUTER`]: viewers never lock
    /// a driver out.
    pub async fn open_session(&self, grant: &ScreenGrant) -> Result<SessionId, ScreenError> {
        let id = SessionId::new();
        // Rows a crashed or redeployed process left open end here, on the
        // computer's next socket.
        let lost = self
            .repo
            .end_lost_sessions(grant.computer_id, SESSION_FRESH_FOR)
            .await
            .map_err(ScreenError::internal)?;
        if lost > 0 {
            tracing::info!(lost, "ended screen sockets a gone process left open");
        }
        let (theirs, everyone) = self
            .repo
            .open_sockets(grant.computer_id, &grant.user_id, SESSION_FRESH_FOR)
            .await
            .map_err(ScreenError::internal)?;
        let computer_full = grant.mode == Mode::View && everyone >= MAX_SOCKETS_PER_COMPUTER;
        if theirs >= MAX_SOCKETS_PER_VIEWER || computer_full {
            return Err(ScreenError::TooManySockets);
        }
        self.repo
            .start_session(id, grant)
            .await
            .map_err(ScreenError::internal)?;
        Ok(id)
    }

    /// Close the audit row of a socket. Its lease, if it drives, stays until
    /// it lapses: a reconnect within [`LEASE_TTL`] can take it back.
    pub async fn close_session(
        &self,
        id: SessionId,
        reason: EndReason,
        bytes_to_viewer: u64,
        bytes_from_viewer: u64,
    ) -> Result<(), ScreenError> {
        self.repo
            .end_session(id, reason, bytes_to_viewer, bytes_from_viewer)
            .await
            .map_err(ScreenError::internal)
    }

    /// Take over the computer for `session`.
    #[tracing::instrument(skip_all, fields(computer.id = %grant.computer_id, screen.session.id = %session, screen.take_over = tracing::field::Empty), err)]
    pub async fn take_over(
        &self,
        grant: &ScreenGrant,
        session: SessionId,
    ) -> Result<TakeOver, ScreenError> {
        if grant.mode != Mode::Drive {
            return Err(ScreenError::DriveNotAllowed);
        }

        // A lapsed lease is released first, so its driver's hand-back is
        // recorded before the next one starts.
        let before = self.lease(grant.computer_id).await?;
        let name = self
            .directory
            .person(&grant.user_id)
            .await
            .map_err(ScreenError::internal)?
            .and_then(|person| person.name);
        let outcome = self
            .repo
            .take_over(grant, session, name, LEASE_TTL)
            .await
            .map_err(ScreenError::internal)?;

        let span = tracing::Span::current();
        match &outcome {
            TakeOver::Taken(lease) => {
                if self.signal.driving(lease).await.is_err() {
                    // The same driver moving to another tab keeps a drive
                    // the agent already heard of: it ends as a hand-back.
                    // A new drive never started.
                    let continues = before.as_ref().is_some_and(|before| {
                        before.driver.user_id.as_ref() == lease.driver.user_id.as_ref()
                            && before.started_at == lease.started_at
                    });
                    let release = if continues {
                        span.record("screen.take_over", "lost_freeze");
                        Release::HandBack {
                            user_id: grant.user_id.clone(),
                            note: None,
                            drive: None,
                            reason: None,
                        }
                    } else {
                        span.record("screen.take_over", "refused");
                        Release::Refused {
                            session_id: session,
                        }
                    };
                    self.repo
                        .release(grant.computer_id, release)
                        .await
                        .map_err(ScreenError::internal)?;
                    // Thaw whatever part of the freeze took.
                    self.signal
                        .released(grant.computer_id, lease.drive_id())
                        .await;
                    return Err(ScreenError::AgentNotPausable);
                }
                span.record("screen.take_over", "taken");
            }
            TakeOver::Busy(_) => {
                span.record("screen.take_over", "busy");
            }
        }
        Ok(outcome)
    }

    /// Keep `session`'s lease alive after input. `None` when it no longer
    /// drives.
    pub async fn renew(
        &self,
        computer: ComputerId,
        session: SessionId,
    ) -> Result<Option<Lease>, ScreenError> {
        let renewed = self
            .repo
            .renew(computer, session, LEASE_TTL)
            .await
            .map_err(ScreenError::internal)?;
        if let Some(lease) = &renewed {
            self.signal.renewed(lease).await;
        }
        Ok(renewed)
    }

    /// Hand the computer back to the agent, if `user` drives it, from
    /// whichever of their sockets; with `drive`, only while that is the
    /// drive under way (`None` when it isn't: a stale tab ends nothing).
    /// `reason` goes to the agent with the hand-back notice.
    #[tracing::instrument(skip_all, fields(computer.id = %computer, screen.hand_back.reason = reason.map(HandBackReason::as_str), screen.handed_back = tracing::field::Empty), err)]
    pub async fn hand_back(
        &self,
        computer: ComputerId,
        user: MacroUserIdStr<'static>,
        note: Option<String>,
        drive: Option<DriveId>,
        reason: Option<HandBackReason>,
    ) -> Result<Option<Lease>, ScreenError> {
        let released = self
            .repo
            .release(
                computer,
                Release::HandBack {
                    user_id: user,
                    note,
                    drive,
                    reason,
                },
            )
            .await
            .map_err(ScreenError::internal)?;
        tracing::Span::current().record("screen.handed_back", released.is_some());
        if let Some(lease) = &released {
            self.signal.released(computer, lease.drive_id()).await;
        }
        Ok(released)
    }

    /// The computer's live lease. A lapsed one is released here.
    pub async fn lease(&self, computer: ComputerId) -> Result<Option<Lease>, ScreenError> {
        let lease = self
            .repo
            .lease(computer)
            .await
            .map_err(ScreenError::internal)?;
        self.live(lease).await
    }

    /// Every lease change from now on, on every replica.
    pub fn changes(&self) -> broadcast::Receiver<ComputerId> {
        self.changes.subscribe()
    }

    /// Wait while a person drives `agent`'s computer, for at most `bound`.
    #[tracing::instrument(skip_all, fields(screen.hold = tracing::field::Empty, computer.id = tracing::field::Empty), err)]
    pub async fn hold_agent(
        &self,
        agent: &MacroUserIdStr<'_>,
        bound: Duration,
    ) -> Result<Hold, ScreenError> {
        let span = tracing::Span::current();

        // Subscribe before reading, so a hand-back between the read and the
        // wait still wakes it.
        let mut changes = self.changes.subscribe();
        let started = tokio::time::Instant::now();
        let deadline = started + bound;
        let mut waited = false;
        loop {
            // The reads (and a lapse's release) count against the bound too:
            // a stalled database answers the request in time, held.
            let read = async {
                let lease = self
                    .repo
                    .agent_lease(agent)
                    .await
                    .map_err(ScreenError::internal)?;
                self.live(lease).await
            };
            let Ok(lease) = tokio::time::timeout_at(deadline, read).await else {
                span.record("screen.hold", "timed_out");
                return Ok(Hold::TimedOut);
            };
            let Some(lease) = lease? else {
                let hold = if waited {
                    Hold::Released {
                        waited: started.elapsed(),
                    }
                } else {
                    Hold::Free
                };
                span.record("screen.hold", if waited { "released" } else { "free" });
                return Ok(hold);
            };
            if !waited {
                span.record("computer.id", tracing::field::display(lease.computer_id));
                waited = true;
            }

            // Wake on a change to this computer's lease, when it would
            // lapse, at the bound, or at the safety re-check.
            let until_lapse = (lease.expires_at - Utc::now())
                .to_std()
                .unwrap_or(Duration::ZERO);
            tokio::select! {
                () = tokio::time::sleep_until(deadline) => {
                    span.record("screen.hold", "timed_out");
                    return Ok(Hold::TimedOut);
                }
                () = changed(&mut changes, lease.computer_id) => {}
                () = tokio::time::sleep(until_lapse) => {}
                () = tokio::time::sleep(HOLD_RECHECK) => {}
            }
        }
    }

    /// One round of keeping agents right after a crash, a lost
    /// notification or a computer that was asleep: lapsed leases are
    /// released, and the owed thaws (least recently tried first) are tried
    /// on the computers that run. A thaw settles when the guest answers;
    /// after [`THAW_FAILURES_BEFORE_DEAD_MAN`] failures on a running computer
    /// (longer than the guest's own timer takes to thaw it), or once
    /// [`OWED_THAW_EXPIRES`] old, it settles anyway. Due every [`REAP_EVERY`]
    /// on each replica.
    #[tracing::instrument(skip_all, fields(screen.lapsed = tracing::field::Empty, screen.owed = tracing::field::Empty, screen.thawed = tracing::field::Empty, screen.asleep = tracing::field::Empty, screen.failed = tracing::field::Empty, screen.given_up = tracing::field::Empty), err)]
    pub async fn reap(&self) -> Result<(), ScreenError> {
        let span = tracing::Span::current();
        let lapsed = self
            .repo
            .lapsed_leases()
            .await
            .map_err(ScreenError::internal)?;
        span.record("screen.lapsed", lapsed.len());
        for computer in lapsed {
            self.lease(computer).await?;
        }
        let owed = self
            .repo
            .owed_thaws()
            .await
            .map_err(ScreenError::internal)?;
        span.record("screen.owed", owed.len());
        if owed.is_empty() {
            return Ok(());
        }
        let computers: Vec<ComputerId> = owed.iter().map(|owed| owed.computer_id).collect();
        let Ok(running) = self.signal.running(&computers).await else {
            tracing::warn!("could not tell which computers run; thaws wait for the next round");
            return Ok(());
        };
        let expired_before = Utc::now()
            - chrono::Duration::from_std(OWED_THAW_EXPIRES).unwrap_or(chrono::Duration::days(7));
        // Failures counted on every replica can pile up quicker than the
        // guest's timer runs: it has certainly fired only once the first
        // failure is older than the timer plus a margin.
        let dead_man_fired_before = Utc::now()
            - chrono::Duration::from_std(GUEST_TIMER + 2 * REAP_EVERY)
                .unwrap_or(chrono::Duration::minutes(5));
        let (mut thawed, mut asleep, mut failed, mut given_up) = (0usize, 0usize, 0usize, 0usize);
        for owed in owed {
            let settled = if owed.ended_at < expired_before {
                given_up += 1;
                Some(ThawSettled::Expired)
            } else if !running.contains(&owed.computer_id) {
                asleep += 1;
                None
            } else {
                match self.signal.thaw(owed.computer_id, &owed.drive).await {
                    Ok(Thawed::Running) => {
                        thawed += 1;
                        Some(ThawSettled::Thawed)
                    }
                    Ok(Thawed::Superseded) => {
                        thawed += 1;
                        Some(ThawSettled::Superseded)
                    }
                    Err(ThawFailed::NotRunning) => {
                        asleep += 1;
                        None
                    }
                    Err(ThawFailed::Failed)
                        if owed.failures + 1 >= THAW_FAILURES_BEFORE_DEAD_MAN
                            && owed
                                .first_failed_at
                                .is_some_and(|first| first < dead_man_fired_before) =>
                    {
                        given_up += 1;
                        tracing::warn!(computer.id = %owed.computer_id, "a thaw kept failing on a running computer; assuming its own timer has thawed the agent");
                        Some(ThawSettled::DeadMan)
                    }
                    Err(ThawFailed::Failed) => {
                        failed += 1;
                        self.repo
                            .thaw_tried(owed.row, true)
                            .await
                            .map_err(ScreenError::internal)?;
                        continue;
                    }
                }
            };
            match settled {
                Some(settled) => self.repo.settle_thaw(owed.row, settled).await,
                None => self.repo.thaw_tried(owed.row, false).await,
            }
            .map_err(ScreenError::internal)?;
        }
        span.record("screen.thawed", thawed);
        span.record("screen.asleep", asleep);
        span.record("screen.failed", failed);
        span.record("screen.given_up", given_up);
        Ok(())
    }

    /// A renewal found the agent not frozen for `drive`: freeze it again
    /// while that drive is still the computer's live one (a drive that
    /// ended is never frozen again), or end the drive when that fails.
    #[tracing::instrument(skip_all, fields(computer.id = %computer, screen.refrozen = tracing::field::Empty), err)]
    pub async fn refreeze(&self, computer: ComputerId, drive: &DriveId) -> Result<(), ScreenError> {
        let Some(lease) = self.lease(computer).await? else {
            tracing::Span::current().record("screen.refrozen", "ended");
            return Ok(());
        };
        if &lease.drive_id() != drive {
            tracing::Span::current().record("screen.refrozen", "superseded");
            return Ok(());
        }
        if self.signal.driving(&lease).await.is_ok() {
            tracing::Span::current().record("screen.refrozen", "frozen");
            return Ok(());
        }
        tracing::Span::current().record("screen.refrozen", "lost");
        self.freeze_lost(computer, drive).await
    }

    /// The guest let the agent run in the middle of `drive` and couldn't
    /// freeze it again: the drive ends (its driver is told, and the agent
    /// gets the hand-back notice), rather than claim the agent is paused.
    #[tracing::instrument(skip_all, fields(computer.id = %computer, screen.ended = tracing::field::Empty), err)]
    pub async fn freeze_lost(
        &self,
        computer: ComputerId,
        drive: &DriveId,
    ) -> Result<(), ScreenError> {
        let lease = self
            .repo
            .lease(computer)
            .await
            .map_err(ScreenError::internal)?;
        let Some(lease) = lease.filter(|lease| &lease.drive_id() == drive) else {
            tracing::Span::current().record("screen.ended", false);
            return Ok(());
        };
        let released = self
            .repo
            .release(
                computer,
                Release::Unpaused {
                    started_at: lease.started_at,
                },
            )
            .await
            .map_err(ScreenError::internal)?;
        tracing::Span::current().record("screen.ended", released.is_some());
        if let Some(released) = &released {
            tracing::warn!("the agent couldn't be kept paused, so the drive ended");
            self.signal.released(computer, released.drive_id()).await;
        }
        Ok(())
    }

    /// How `lease`'s drive ended, if it has.
    pub async fn drive_end(&self, lease: &Lease) -> Result<Option<DriveEnd>, ScreenError> {
        self.repo
            .drive_end(lease.computer_id, lease.started_at)
            .await
            .map_err(ScreenError::internal)
    }

    /// Mark an open socket as still there; due every [`SESSION_TOUCH_EVERY`].
    /// False when its row was ended meanwhile (another socket found it
    /// stale and ended it as lost): it no longer keeps the computer awake,
    /// so the socket must end.
    pub async fn touch_session(&self, id: SessionId) -> Result<bool, ScreenError> {
        self.repo
            .touch_session(id)
            .await
            .map_err(ScreenError::internal)
    }

    /// The agent's notices not yet delivered, claimed for one request: no
    /// other request gets them until [`Self::notices_returned`] gives them
    /// back, or the claim runs out. [`Self::notices_delivered`] says the
    /// request carrying them succeeded.
    #[tracing::instrument(skip_all, fields(notices = tracing::field::Empty), err)]
    pub async fn claim_notices(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Vec<PendingNotice>, ScreenError> {
        let claimed = self
            .repo
            .claim_notices(agent, NOTICE_KEPT_FOR, NOTICE_CLAIMED_FOR)
            .await
            .map_err(ScreenError::internal)?;
        tracing::Span::current().record("notices", claimed.len());
        Ok(claimed)
    }

    /// The agent's notices not yet delivered, claimed as
    /// [`Self::claim_notices`] does. When there are none, waits up to `wait`
    /// for a lease change (any computer's: notices are written only with
    /// one) and claims again; `stop` ends the wait early with none. Claims
    /// that are never acknowledged ([`Self::notices_acknowledged`]) come back
    /// after [`NOTICE_CLAIMED_FOR`].
    pub async fn wait_for_notices(
        &self,
        agent: &MacroUserIdStr<'_>,
        wait: Duration,
        stop: impl std::future::Future<Output = ()>,
    ) -> Result<WaitedNotices, ScreenError> {
        // Subscribed before the first claim, so a notice written between the
        // claim and the wait still wakes it.
        let mut changes = self.changes.subscribe();
        let deadline = tokio::time::Instant::now() + wait;
        let mut stop = std::pin::pin!(stop);
        let mut waited = false;
        loop {
            let notices = self.claim_notices(agent).await?;
            if !notices.is_empty() {
                return Ok(WaitedNotices { notices, waited });
            }
            let woken = tokio::select! {
                () = tokio::time::sleep_until(deadline) => false,
                () = &mut stop => false,
                woken = any_change(&mut changes) => woken,
            };
            if !woken {
                return Ok(WaitedNotices {
                    notices: Vec::new(),
                    waited: waited || !wait.is_zero(),
                });
            }
            waited = true;
        }
    }

    /// The request carrying these notices failed: the next one carries them.
    #[tracing::instrument(skip_all, fields(notices = claims.len()), err)]
    pub async fn notices_returned(&self, claims: &[NoticeClaim]) -> Result<(), ScreenError> {
        if claims.is_empty() {
            return Ok(());
        }
        self.repo
            .unclaim_notices(claims)
            .await
            .map_err(ScreenError::internal)
    }

    /// The request carrying these notices succeeded: they are delivered.
    #[tracing::instrument(skip_all, fields(notices = claims.len()), err)]
    pub async fn notices_delivered(&self, claims: &[NoticeClaim]) -> Result<(), ScreenError> {
        if claims.is_empty() {
            return Ok(());
        }
        self.repo
            .delete_notices(claims)
            .await
            .map_err(ScreenError::internal)
    }

    /// The agent says these notices reached it: they are deleted, whoever
    /// holds the claim. Only the agent's own: an id of another agent's
    /// notice, or of one already gone, deletes nothing. How many were.
    #[tracing::instrument(skip_all, fields(notices = ids.len(), notices.deleted = tracing::field::Empty), err)]
    pub async fn notices_acknowledged(
        &self,
        agent: &MacroUserIdStr<'_>,
        ids: &[Uuid],
    ) -> Result<u64, ScreenError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let deleted = self
            .repo
            .delete_agent_notices(agent, ids)
            .await
            .map_err(ScreenError::internal)?;
        tracing::Span::current().record("notices.deleted", deleted);
        Ok(deleted)
    }

    /// `lease` if it still holds; a lapsed one is released, with its
    /// hand-back recorded and the guest told. A lapsed one that a take-over
    /// replaced before the release ran is still the computer's lease: the
    /// release removes nothing, and the replacement is read and returned
    /// while it holds.
    async fn live(&self, lease: Option<Lease>) -> Result<Option<Lease>, ScreenError> {
        let Some(lease) = lease else {
            return Ok(None);
        };
        if lease.is_live(Utc::now()) {
            return Ok(Some(lease));
        }
        let released = self
            .repo
            .release(lease.computer_id, Release::Lapsed)
            .await
            .map_err(ScreenError::internal)?;
        if let Some(released) = &released {
            self.signal
                .released(released.computer_id, released.drive_id())
                .await;
            return Ok(None);
        }
        let replacement = self
            .repo
            .lease(lease.computer_id)
            .await
            .map_err(ScreenError::internal)?;
        Ok(replacement.filter(|replacement| replacement.is_live(Utc::now())))
    }
}

/// Tickets per person in a sliding window, on this replica: a person with a
/// stuck reconnect loop can't flood the guest with sockets.
#[derive(Default)]
struct TicketLimiter {
    issued: Mutex<HashMap<String, Vec<tokio::time::Instant>>>,
}

impl TicketLimiter {
    fn admit(&self, user: &MacroUserIdStr<'_>, now: tokio::time::Instant) -> bool {
        // A poisoned lock still holds a usable count.
        let mut issued = self
            .issued
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        issued.retain(|_, times| {
            times.retain(|time| now.duration_since(*time) < TICKET_WINDOW);
            !times.is_empty()
        });
        let times = issued.entry(user.as_ref().to_owned()).or_default();
        if times.len() >= MAX_TICKETS_PER_WINDOW as usize {
            return false;
        }
        times.push(now);
        true
    }
}

/// Resolves on the next change to `computer`'s lease, or when changes were
/// missed.
async fn changed(changes: &mut broadcast::Receiver<ComputerId>, computer: ComputerId) {
    loop {
        match changes.recv().await {
            Ok(changed) if changed == computer => return,
            Ok(_) => {}
            Err(broadcast::error::RecvError::Lagged(_)) => return,
            // No listener any more; the lapse and re-check timers still wake.
            Err(broadcast::error::RecvError::Closed) => std::future::pending::<()>().await,
        }
    }
}

/// Resolves true on the next change to any computer's lease, or when
/// changes were missed; never once the listener is gone (the caller's
/// deadline ends the wait).
async fn any_change(changes: &mut broadcast::Receiver<ComputerId>) -> bool {
    match changes.recv().await {
        Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => true,
        Err(broadcast::error::RecvError::Closed) => std::future::pending().await,
    }
}

/// What storage keeps of a ticket.
pub fn ticket_hash(secret: &TicketSecret) -> TicketHash {
    Sha256::digest(secret.expose().as_bytes()).into()
}
