//! The fan-out cap: how many sessions agents opened for one person may run a
//! turn at once. The rest wait, in order, and run as earlier ones finish.
//! Sessions a person opened are never held.

use std::num::NonZeroU16;

use agent_session::domain::error::Result;
use agent_session::domain::model::AgentSessionId;
use macro_user_id::user_id::MacroUserIdStr;

/// How many sessions agents opened for one person may run a turn at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaxLiveFanout(NonZeroU16);

/// The cap every host holds people to. The same everywhere; a per-team cap
/// would be data, not configuration.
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
        /// How many of the person's sessions wait ahead of it.
        ahead: u32,
    },
}

/// Durable running slots and waiting lines, one per person. Object safe
/// because the host composes it into the shared harness.
#[async_trait::async_trait]
pub trait FanoutSlots: Send + Sync + 'static {
    /// Let the session run a turn when fewer than the cap of the person's
    /// agent-opened sessions are running and none waits ahead of it;
    /// otherwise put it in line. Repeating a claim keeps its place.
    async fn claim(
        &self,
        user: &MacroUserIdStr<'static>,
        session: AgentSessionId,
    ) -> Result<SlotClaim>;

    /// Give back the session's slot, or its place in line: it has nothing
    /// left to run.
    async fn release(&self, session: AgentSessionId) -> Result<()>;

    /// Give back the session's running slot but keep its place in line, if
    /// it has one: its turn could not start. A claim that failed left the
    /// session waiting, so the sweep tries it again.
    async fn give_back(&self, session: AgentSessionId) -> Result<()>;

    /// The person's waiting sessions, oldest first, at most `limit`.
    async fn waiting(
        &self,
        user: &MacroUserIdStr<'static>,
        limit: u16,
    ) -> Result<Vec<AgentSessionId>>;

    /// People with a session waiting, at most `limit`.
    async fn waiting_users(&self, limit: u16) -> Result<Vec<MacroUserIdStr<'static>>>;

    /// The cap the slots are held to.
    fn max_live(&self) -> MaxLiveFanout;
}

/// No cap: every claim runs. For harnesses built without a slot store, such
/// as tests that do not exercise the cap.
pub struct UncappedFanout;

#[async_trait::async_trait]
impl FanoutSlots for UncappedFanout {
    async fn claim(&self, _: &MacroUserIdStr<'static>, _: AgentSessionId) -> Result<SlotClaim> {
        Ok(SlotClaim::Running)
    }

    async fn release(&self, _: AgentSessionId) -> Result<()> {
        Ok(())
    }

    async fn give_back(&self, _: AgentSessionId) -> Result<()> {
        Ok(())
    }

    async fn waiting(&self, _: &MacroUserIdStr<'static>, _: u16) -> Result<Vec<AgentSessionId>> {
        Ok(Vec::new())
    }

    async fn waiting_users(&self, _: u16) -> Result<Vec<MacroUserIdStr<'static>>> {
        Ok(Vec::new())
    }

    fn max_live(&self) -> MaxLiveFanout {
        MaxLiveFanout::new(NonZeroU16::MAX)
    }
}
