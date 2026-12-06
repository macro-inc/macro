//! A computer that runs an agent teammate.
//!
//! This crate knows only which agent account a computer runs; the persona
//! (its credentials, workspace and prompt) belongs to `team_agents`. At
//! the agent's first start the harness asks an [`AgentEnrollmentSource`] for
//! the agent's environment and hands it to the guest daemon in
//! `agent.deliver` ([`AgentEnrollment::deliver_command`]), which writes it
//! where the guest's brain reads it.

use std::{collections::BTreeMap, future::Future, pin::Pin};

use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};

use crate::domain::{enrollment::EnrollmentGeneration, ids::ComputerId};

#[cfg(test)]
mod test;

/// An environment variable name an agent enrollment may set: upper-case
/// ASCII letters, digits and underscores, starting with a letter.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct AgentEnvKey(String);

/// The name is not a valid environment variable name.
#[derive(Debug, thiserror::Error)]
#[error("invalid agent environment variable name")]
pub struct InvalidAgentEnvKey;

impl AgentEnvKey {
    /// Validate a name.
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidAgentEnvKey> {
        let value = value.into();
        if teammate_guest_protocol::command::Environment::valid_name(&value) {
            Ok(Self(value))
        } else {
            Err(InvalidAgentEnvKey)
        }
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for AgentEnvKey {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

/// The agent's environment: credentials and addresses, one line each.
/// Debug shows only the names, and the values are wiped when dropped.
#[derive(Clone, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct AgentEnv(BTreeMap<AgentEnvKey, String>);

/// A value spans lines, so it could inject another variable.
#[derive(Debug, thiserror::Error)]
#[error("agent environment values must be single lines")]
pub struct MultilineAgentEnvValue;

impl AgentEnv {
    /// Take validated names and single-line values.
    pub fn new(values: BTreeMap<AgentEnvKey, String>) -> Result<Self, MultilineAgentEnvValue> {
        let env = Self(values);
        if !env
            .0
            .values()
            .all(|value| teammate_guest_protocol::command::Environment::valid_value(value))
        {
            return Err(MultilineAgentEnvValue);
        }
        Ok(env)
    }

    /// The variables, for writing the guest's environment file.
    pub fn expose(&self) -> &BTreeMap<AgentEnvKey, String> {
        &self.0
    }
}

impl<'de> Deserialize<'de> for AgentEnv {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::new(BTreeMap::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl std::fmt::Debug for AgentEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentEnv")
            .field("keys", &self.0.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl Drop for AgentEnv {
    fn drop(&mut self) {
        for value in self.0.values_mut() {
            zeroize::Zeroize::zeroize(value);
        }
    }
}

/// What the guest needs to run the agent a computer was bought for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentEnrollment {
    /// The agent's Macro account.
    pub agent_user_id: MacroUserIdStr<'static>,
    /// The environment the guest's brain runs with. Never the computer's
    /// browser network key, which the agent must not read.
    pub env: AgentEnv,
    /// The computer's browser network key, apart from `env`: only the
    /// browser network gets it ([`Self::deliver_command`]). An older issuer
    /// leaves it out, so its computers get no key and browse directly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser_network_key: Option<AgentSecret>,
}

/// What the browser network reads from the agent's environment besides
/// the computer's browser network key (`nix/macro-box/files/agent-browser-net`).
const BROWSER_NETWORK_VARIABLES: [&str; 4] = [
    "OVERRIDE_AGENT_HARNESS_SERVICE_URL",
    "MACRO_GATEWAY",
    "OVERRIDE_AGENT_HARNESS_EGRESS_URL",
    "MACRO_API_KEY",
];

impl AgentEnrollment {
    /// The guest daemon's `agent.deliver`: the agent's environment, and
    /// apart from it what the browser network loads (the computer's browser
    /// network key and the addresses and key it needs). Without a browser
    /// network key the browser network gets nothing, and the agent's browser
    /// browses directly.
    pub fn deliver_command(&self) -> teammate_guest_protocol::command::AgentCommand {
        use teammate_guest_protocol::command::{AgentCommand, BROWSER_NETWORK_KEY, Environment};

        let environment: BTreeMap<String, String> = self
            .env
            .expose()
            .iter()
            .map(|(key, value)| (key.as_str().to_owned(), value.clone()))
            .collect();
        let mut browser_network = BTreeMap::new();
        if let Some(key) = &self.browser_network_key {
            browser_network.insert(BROWSER_NETWORK_KEY.to_owned(), key.expose().to_owned());
            for name in BROWSER_NETWORK_VARIABLES {
                if let Some(value) = environment.get(name) {
                    browser_network.insert(name.to_owned(), value.clone());
                }
            }
        }
        AgentCommand::Deliver {
            environment: Environment(environment),
            browser_network: Environment(browser_network),
        }
    }
}

/// A credential for the computer, apart from the agent's environment.
/// Debug never shows it, and it is wiped when dropped.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AgentSecret(String);

impl AgentSecret {
    /// Wrap a credential.
    pub fn new(value: String) -> Self {
        Self(value)
    }

    /// The credential itself, for the computer only.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for AgentSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AgentSecret(..)")
    }
}

impl Drop for AgentSecret {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.0);
    }
}

/// Issuing an agent enrollment failed. Never carries a credential.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AgentEnrollmentError {
    /// No source is configured, so an agent computer cannot enroll.
    #[error("agent enrollment is not configured")]
    Unavailable,
    /// The computer or its agent no longer exists.
    #[error("agent computer not found")]
    NotFound,
    /// The source failed.
    #[error("agent enrollment issuance failed")]
    IssuanceFailed,
}

/// A boxed issuance, so the operator can hold any source.
pub type AgentEnrollmentFuture<'a> = Pin<
    Box<dyn Future<Output = Result<Option<AgentEnrollment>, AgentEnrollmentError>> + Send + 'a>,
>;

/// Issues the agent part of a computer's enrollment.
pub trait AgentEnrollmentSource: Send + Sync + 'static {
    /// The agent's enrollment for this guest creation, or `None` when the
    /// computer runs no agent. Each call may mint fresh credentials.
    fn issue(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> AgentEnrollmentFuture<'_>;

    /// [`Self::issue`] again for the running guest of `generation`, to hand
    /// the agent a changed environment
    /// ([`agent_redelivery`](crate::domain::agent_redelivery)): the agent's
    /// current API key keeps working until it reports online with the new one.
    fn redeliver(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> AgentEnrollmentFuture<'_>;
}

/// For deployments without agent teammates: every computer enrolls without
/// an agent.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoAgentEnrollment;

impl AgentEnrollmentSource for NoAgentEnrollment {
    fn issue(&self, _: ComputerId, _: EnrollmentGeneration) -> AgentEnrollmentFuture<'_> {
        Box::pin(async { Ok(None) })
    }

    fn redeliver(&self, _: ComputerId, _: EnrollmentGeneration) -> AgentEnrollmentFuture<'_> {
        Box::pin(async { Ok(None) })
    }
}

/// Which agent each computer runs.
pub trait ComputerAgents: Send + Sync + 'static {
    /// Storage failure.
    type Error: std::error::Error + Send + Sync + 'static;

    /// The agent a computer was bought for, if any.
    fn agent_of(
        &self,
        computer: ComputerId,
    ) -> impl Future<Output = Result<Option<MacroUserIdStr<'static>>, Self::Error>> + Send;

    /// The team's computer bought for this agent, if any.
    fn computer_for_agent(
        &self,
        team_id: uuid::Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<ComputerId>, Self::Error>> + Send;

    /// Whether a computer runs this agent for the team: bought (not a
    /// purchase still confirming) and not released.
    fn has_live_computer(
        &self,
        team_id: uuid::Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, Self::Error>> + Send;

    /// The live computer (bought, not being destroyed) that runs this agent,
    /// in whichever team: an agent account belongs to one team.
    fn live_computer_of_agent(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<ComputerId>, Self::Error>> + Send;
}
