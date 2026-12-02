//! The fan-out cap for agent teammates: how many sessions caused in one
//! teammate's chain may run a turn at once. The rest wait, in order, and run
//! as earlier ones finish. Sessions in a chain a person or a routine started
//! are never held, and neither are sessions a teammate asks for directly.

use std::num::NonZeroU16;

use agent_session::domain::error::Result;
use agent_session::domain::model::AgentSessionId;
use macro_user_id::user_id::MacroUserIdStr;

#[cfg(test)]
mod test;

/// How many sessions caused in one teammate's chain may run a turn at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaxLiveFanout(NonZeroU16);

/// The cap every host holds teammates to. The same everywhere; a per-team
/// cap would be data, not configuration.
pub const MAX_LIVE_FANOUT: MaxLiveFanout = MaxLiveFanout::new(NonZeroU16::new(3).unwrap());

impl MaxLiveFanout {
    /// A cap of `sessions` at once.
    #[must_use]
    pub const fn new(sessions: NonZeroU16) -> Self {
        Self(sessions)
    }

    /// The cap.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0.get()
    }
}

/// What a session that asked to run a turn got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotClaim {
    /// It may run now.
    Running,
    /// It waits for a slot.
    Waiting {
        /// How many of the teammate's sessions wait ahead of it.
        ahead: u32,
    },
}

/// Durable running slots and waiting lines, one per teammate. Object safe
/// because the host composes it into the shared harness.
#[async_trait::async_trait]
pub trait FanoutSlots: Send + Sync + 'static {
    /// Whether `user` is an agent teammate's account, whose chains the cap
    /// holds.
    async fn is_teammate(&self, user: &MacroUserIdStr<'static>) -> Result<bool>;

    /// Let the session run a turn when fewer than the cap of the teammate's
    /// held sessions are running and none waits ahead of it; otherwise put
    /// it in line. Repeating a claim keeps its place.
    async fn claim(
        &self,
        teammate: &MacroUserIdStr<'static>,
        session: AgentSessionId,
    ) -> Result<SlotClaim>;

    /// Give back the session's slot, or its place in line: it has nothing
    /// left to run.
    async fn release(&self, session: AgentSessionId) -> Result<()>;

    /// Give back the session's running slot and put it back in line: its
    /// turn could not start, and its queue is still there. It waits at the
    /// back, and the sweep tries it again no sooner than
    /// a minute later, so a session that keeps failing neither holds a slot
    /// nor is retried every round. A claim that failed left the session
    /// waiting already.
    async fn give_back(&self, session: AgentSessionId) -> Result<()>;

    /// The teammate's oldest waiting sessions, as many as it has slots free.
    async fn wakeable(&self, teammate: &MacroUserIdStr<'static>) -> Result<Vec<AgentSessionId>>;

    /// Teammates with a session waiting, at most `limit`, longest waiting
    /// first.
    async fn waiting_teammates(&self, limit: u16) -> Result<Vec<MacroUserIdStr<'static>>>;

    /// The cap the slots are held to.
    fn max_live(&self) -> MaxLiveFanout;
}

/// The slot store a harness has until its host sets one. A session that
/// would be held fails rather than run past a cap nobody configured, and
/// asking whether a chain is held fails the same way.
pub(crate) struct UnconfiguredFanout;

impl UnconfiguredFanout {
    fn error() -> agent_session::domain::error::AgentSessionError {
        anyhow::anyhow!("fan-out slots are not configured on this harness").into()
    }
}

#[async_trait::async_trait]
impl FanoutSlots for UnconfiguredFanout {
    async fn is_teammate(&self, _: &MacroUserIdStr<'static>) -> Result<bool> {
        Err(Self::error())
    }

    async fn claim(&self, _: &MacroUserIdStr<'static>, _: AgentSessionId) -> Result<SlotClaim> {
        Err(Self::error())
    }

    async fn release(&self, _: AgentSessionId) -> Result<()> {
        Err(Self::error())
    }

    async fn give_back(&self, _: AgentSessionId) -> Result<()> {
        Err(Self::error())
    }

    async fn wakeable(&self, _: &MacroUserIdStr<'static>) -> Result<Vec<AgentSessionId>> {
        Err(Self::error())
    }

    async fn waiting_teammates(&self, _: u16) -> Result<Vec<MacroUserIdStr<'static>>> {
        Err(Self::error())
    }

    fn max_live(&self) -> MaxLiveFanout {
        MAX_LIVE_FANOUT
    }
}

/// No teammates: nothing is ever held. For harness tests that do not
/// exercise the cap.
#[cfg(test)]
pub(crate) struct NoTeammates;

#[cfg(test)]
#[async_trait::async_trait]
impl FanoutSlots for NoTeammates {
    async fn is_teammate(&self, _: &MacroUserIdStr<'static>) -> Result<bool> {
        Ok(false)
    }

    async fn claim(&self, _: &MacroUserIdStr<'static>, _: AgentSessionId) -> Result<SlotClaim> {
        unreachable!("no session is in a teammate's chain")
    }

    async fn release(&self, _: AgentSessionId) -> Result<()> {
        unreachable!("no session is in a teammate's chain")
    }

    async fn give_back(&self, _: AgentSessionId) -> Result<()> {
        unreachable!("no session is in a teammate's chain")
    }

    async fn wakeable(&self, _: &MacroUserIdStr<'static>) -> Result<Vec<AgentSessionId>> {
        Ok(Vec::new())
    }

    async fn waiting_teammates(&self, _: u16) -> Result<Vec<MacroUserIdStr<'static>>> {
        Ok(Vec::new())
    }

    fn max_live(&self) -> MaxLiveFanout {
        MAX_LIVE_FANOUT
    }
}
