//! Re-handing a running agent teammate its environment, for an operator.
//!
//! The agent gets its environment from the harness only during its first
//! start (`Effect::DeliverAgent` while `awaiting_agent`), and the guest keeps
//! it on its data disk across restarts and image upgrades, so a change to
//! what the environment holds (a new address, say) never reaches a running
//! agent. A redelivery issues the environment again for the computer's
//! current guest (the same enrollment generation) and hands it down macrod's
//! live socket; the guest installs it and restarts the agent.
//!
//! The agent's current API key keeps working until the agent reports online
//! with the new one (`team_agents`' online report retires the keys it
//! replaced), so a redelivery that never reaches the agent leaves its Macro
//! access as it was. Its repository token and the computer's browser network
//! key are single credentials, replaced when issued.

use harness_id::HarnessId;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};

use crate::domain::enrollment::EnrollmentGeneration;
use crate::domain::ids::ComputerId;
use crate::domain::lifecycle::{ComputerState, Phase};
use crate::domain::service::ComputerError;

#[cfg(test)]
mod test;

/// What a redelivery did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRedelivery {
    /// The agent's computer.
    pub computer_id: ComputerId,
    /// The guest creation the environment was issued for: the running one.
    pub generation: EnrollmentGeneration,
    /// Whether macrod's socket took the new environment. False when it
    /// could not be issued or sent, or no replica answered in time.
    pub delivered: bool,
    /// What becomes of the agent's previous API key.
    pub revocation: Revocation,
}

impl AgentRedelivery {
    /// The outcome of handing `generation`'s environment to `computer_id`.
    pub fn new(computer_id: ComputerId, generation: EnrollmentGeneration, delivered: bool) -> Self {
        Self {
            computer_id,
            generation,
            delivered,
            revocation: if delivered {
                Revocation::Pending
            } else {
                Revocation::Kept
            },
        }
    }
}

/// What becomes of the agent's previous API key after a redelivery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::AsRefStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum Revocation {
    /// Revoked when the agent reports online with the new key, which the
    /// guest's restart onto the new environment does.
    Pending,
    /// The environment was not handed over: the previous key stays the
    /// agent's. A key issued for it stays unused until a later redelivery
    /// is confirmed or the guest is recreated. If it was issued, the
    /// agent's repository token and browser network key were replaced and
    /// the agent can't use its old ones: redeliver again.
    Kept,
}

/// Why a computer can't be redelivered its agent now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub enum NotRedeliverable {
    /// It runs no agent teammate.
    #[error("the computer runs no agent teammate")]
    NoAgent,
    /// It is not running (off, starting, crashed or released).
    #[error("the computer is not running")]
    NotRunning,
    /// macrod is not connected (it may be hibernated); nothing could take
    /// the environment.
    #[error("the computer's macrod is not connected")]
    MacrodDisconnected,
    /// The agent's first start is not over; it is handed its environment
    /// when macrod connects.
    #[error("the agent's first start is not over; it is handed its environment then")]
    FirstStart,
    /// A move, image upgrade or runtime update holds it.
    #[error("a move, image upgrade or runtime update holds the computer")]
    Held,
    /// Another redelivery of it is under way: two at once could leave the
    /// agent on the older key after the newer one retired it.
    #[error("another redelivery of this computer is under way")]
    UnderWay,
}

/// What handing a redelivery to macrod's socket came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedeliveryHandOff {
    /// The replica holding the socket sent it.
    Sent,
    /// It could not be issued or sent, or no replica answered in time.
    NotSent,
    /// Another redelivery of the computer holds it; nothing was issued.
    UnderWay,
}

/// A redelivery that did not happen.
#[derive(Debug, thiserror::Error)]
pub enum AgentRedeliveryError {
    /// No computer (or none for the agent).
    #[error("computer not found")]
    NotFound,
    /// The computer can't take its agent now.
    #[error(transparent)]
    NotRedeliverable(#[from] NotRedeliverable),
    /// Reading the computer or handing over failed.
    #[error(transparent)]
    Computer(ComputerError),
}

impl From<ComputerError> for AgentRedeliveryError {
    fn from(error: ComputerError) -> Self {
        match error {
            ComputerError::NotFound => Self::NotFound,
            error => Self::Computer(error),
        }
    }
}

/// The harness the agent's environment can be handed to now, or why none:
/// a running computer past its agent's first start, with macrod connected.
/// Holds and whether it runs an agent are its storage's to say.
pub fn redeliverable(
    state: &ComputerState,
    harness: Option<HarnessId>,
) -> Result<HarnessId, NotRedeliverable> {
    if state.phase != Phase::Running {
        return Err(NotRedeliverable::NotRunning);
    }
    if state.awaiting_agent {
        return Err(NotRedeliverable::FirstStart);
    }
    match harness {
        Some(harness) if state.macrod_connected => Ok(harness),
        _ => Err(NotRedeliverable::MacrodDisconnected),
    }
}

/// Re-hands running agent teammates their environment.
pub trait AgentRedeliveries: Send + Sync + 'static {
    /// Redeliver the agent of `computer_id`.
    fn redeliver_agent(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<AgentRedelivery, AgentRedeliveryError>> + Send;

    /// Redeliver `agent` on its live computer.
    fn redeliver_agent_of(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<AgentRedelivery, AgentRedeliveryError>> + Send;
}
