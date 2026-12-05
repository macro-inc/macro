//! Who pays for an agent session's model work: the agent's own key, or the
//! owner's Macro allowance.
//!
//! This is the only place that decides it. The harness asks [`SessionFunding::admit`]
//! before it opens a session or accepts a turn, and the in-memory runtime asks
//! [`SessionFunding::fund_turn`] before each turn. A turn can only run with the
//! [`TurnFunding`] this returns, so no path can run Macro-funded work without
//! admission, or charge the allowance of an agent that runs on its key.

#[cfg(test)]
mod test;

use std::sync::Arc;

use ai_billing_core::{AiAdmissionError, AiAdmissionService};
use ai_usage_core::AiFeature;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use tracing::Instrument as _;

use crate::models::{AgentKeyError, ModelProvider, UsableAgentKey};
use crate::ports::{AgentKeys, NoAgentKeys};

/// Decides, for agent session work, whether it runs on the agent's own key or
/// is admitted against the session owner's Macro allowance.
///
/// Holds the session features' only admission service: hosts hand it the
/// billing admission and the agent keys together, so neither can be wired
/// without the other. Only a host's composition root builds one with
/// [`Self::new`] (ast-grep `rust-session-funding-built-by-hosts`); everything
/// else clones that one, or starts from [`Self::unconfigured`], which funds
/// nothing.
#[derive(Clone)]
pub struct SessionFunding {
    keys: Arc<dyn AgentKeys>,
    admission: Arc<dyn AiAdmissionService>,
}

impl std::fmt::Debug for SessionFunding {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SessionFunding")
            .finish_non_exhaustive()
    }
}

/// Admission for a host that wired none: every request is unavailable.
struct Unconfigured;

impl AiAdmissionService for Unconfigured {
    fn admit<'a>(
        &'a self,
        _user: &'a MacroUserIdStr<'_>,
        _feature: AiFeature,
    ) -> ai_billing_core::AdmissionFuture<'a> {
        Box::pin(async { Err(AiAdmissionError::Unavailable) })
    }
}

/// What admitted work runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Funder {
    /// The agent's own key, for this provider. The allowance was not asked.
    AgentKey(ModelProvider),
    /// Macro usage, admitted against the owner's allowance.
    Macro,
}

/// What one turn runs on. Only [`SessionFunding::fund_turn`] makes one, so a
/// turn that holds it was either admitted or runs on the agent's key.
#[derive(Clone)]
pub struct TurnFunding {
    key: Option<Arc<UsableAgentKey>>,
}

impl std::fmt::Debug for TurnFunding {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TurnFunding")
            .field("provider", &self.provider())
            .finish()
    }
}

impl TurnFunding {
    /// The key the turn runs on, or `None` when Macro usage admitted it.
    #[must_use]
    pub fn agent_key(&self) -> Option<&UsableAgentKey> {
        self.key.as_deref()
    }

    /// The provider of the key the turn runs on.
    #[must_use]
    pub fn provider(&self) -> Option<ModelProvider> {
        self.key.as_ref().map(|key| key.key.provider())
    }

    /// Whether the turn may call `model`: any model on Macro usage, only the
    /// key's provider's models on a key.
    #[must_use]
    pub fn serves(&self, model: &str) -> bool {
        self.provider()
            .is_none_or(|provider| ModelProvider::of_model(model) == Some(provider))
    }
}

/// Why a turn has nothing to run on.
#[derive(Debug, thiserror::Error)]
pub enum TurnFundingError {
    /// The owner's allowance refused it, or could not be checked.
    #[error(transparent)]
    Admission(#[from] AiAdmissionError),
    /// The agent's key could not be read. Retryable; the turn never falls
    /// back to the allowance, which the owner didn't choose.
    #[error("the agent's API key could not be read")]
    KeyUnavailable(#[source] AgentKeyError),
    /// The agent runs on its key, and the key's provider doesn't serve the
    /// session's model.
    #[error("This agent runs on its {} API key. Choose a {} model.", .0.display_name(), .0.display_name())]
    WrongModel(ModelProvider),
}

impl SessionFunding {
    /// Decide with `keys` and admit Macro usage with `admission`. For a
    /// host's composition root and tests only.
    #[must_use]
    pub fn new(keys: Arc<dyn AgentKeys>, admission: Arc<dyn AiAdmissionService>) -> Self {
        Self { keys, admission }
    }

    /// Funding for a host that hasn't configured any: no agent has a key and
    /// every admission is unavailable, so nothing runs until the host passes
    /// its own. Fails closed: never charges or skips the allowance.
    #[must_use]
    pub fn unconfigured() -> Self {
        Self::new(Arc::new(NoAgentKeys), Arc::new(Unconfigured))
    }

    /// Admit new work for a session of `agent` (none for a session with no
    /// agent) owned by `owner`, metered as `feature`: opening it, or accepting
    /// a turn. Work an agent runs on its usable key never asks the allowance.
    ///
    /// A key that cannot be read answers [`AiAdmissionError::Unavailable`]
    /// (retryable), as [`Self::fund_turn`] would: the work is neither refused
    /// as over the allowance nor charged to it.
    pub async fn admit(
        &self,
        agent: Option<Uuid>,
        owner: &MacroUserIdStr<'_>,
        feature: AiFeature,
    ) -> Result<Funder, AiAdmissionError> {
        let provider = self
            .key_provider(agent, owner)
            .await
            .map_err(|_| AiAdmissionError::Unavailable)?;
        if let Some(provider) = provider {
            return Ok(Funder::AgentKey(provider));
        }
        self.admission.admit(owner, feature).await?;
        Ok(Funder::Macro)
    }

    /// Fund one turn of `model` for a session of `agent` owned by `owner`:
    /// the agent's key, decrypted for this turn, or Macro usage admitted as
    /// `feature`.
    pub async fn fund_turn(
        &self,
        agent: Option<Uuid>,
        owner: &MacroUserIdStr<'_>,
        feature: AiFeature,
        model: &str,
    ) -> Result<TurnFunding, TurnFundingError> {
        let key = match agent {
            Some(agent) => self
                .lookup(agent, self.keys.usable_key(agent, owner))
                .await
                .map_err(TurnFundingError::KeyUnavailable)?,
            None => None,
        };
        let funding = TurnFunding {
            key: key.map(Arc::new),
        };
        match funding.provider() {
            Some(provider) if !funding.serves(model) => Err(TurnFundingError::WrongModel(provider)),
            Some(_) => Ok(funding),
            None => {
                self.admission.admit(owner, feature).await?;
                Ok(funding)
            }
        }
    }

    /// The provider of the key `agent` runs on for sessions `owner` owns,
    /// without decrypting it: what the session offers models from.
    pub async fn key_provider(
        &self,
        agent: Option<Uuid>,
        owner: &MacroUserIdStr<'_>,
    ) -> Result<Option<ModelProvider>, AgentKeyError> {
        let Some(agent) = agent else {
            return Ok(None);
        };
        self.lookup(agent, self.keys.usable_provider(agent, owner))
            .await
    }

    /// One key lookup, on its own span with its outcome.
    async fn lookup<T>(
        &self,
        agent: Uuid,
        read: impl Future<Output = Result<Option<T>, AgentKeyError>>,
    ) -> Result<Option<T>, AgentKeyError> {
        let span = tracing::info_span!(
            "agent.funding.agent_key",
            bot_id = %agent,
            agent.funding.agent_key = tracing::field::Empty,
        );
        let found = read.instrument(span.clone()).await;
        match &found {
            Ok(key) => {
                span.record("agent.funding.agent_key", key.is_some());
            }
            Err(error) => span.in_scope(|| {
                tracing::error!(error = ?error, "could not read the agent's API key");
            }),
        }
        found
    }
}
