//! The agent and model a user's new conversations start on.

use super::error::{AgentSessionError, Result};

/// Longest agent id or model id a default may name. Agent ids are bot uuids or
/// `macro`; model ids come from a runtime's catalog.
const MAX_ID_LENGTH: usize = 256;

/// A user's defaults for new conversations, one per composer mode.
///
/// `None` means the user has not chosen one, and the composer keeps its own
/// choice (the agent and model last used).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentDefaults {
    /// Where new chat conversations start.
    pub chat: Option<AgentDefault>,
    /// Where new coding conversations start.
    pub code: Option<AgentDefault>,
}

/// One default: an agent, which also fixes the runtime it runs on, and a model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentDefault {
    /// `macro` for Macro's own agent, else the bot id of a saved agent.
    pub agent_id: String,
    /// A model from the agent's catalog, or a release channel (`channel:<id>`)
    /// that the web app resolves to the channel's newest model when a
    /// conversation starts; `None` follows the agent's own default. Stored
    /// as given.
    pub model: Option<String>,
}

impl AgentDefaults {
    /// Rejects empty or oversized ids. Whether the agent and model still exist
    /// is decided when a conversation starts: they can change after saving.
    pub fn validate(&self) -> Result<()> {
        for default in [&self.chat, &self.code].into_iter().flatten() {
            let ids = std::iter::once(default.agent_id.as_str()).chain(default.model.as_deref());
            for id in ids {
                if id.trim().is_empty() || id.len() > MAX_ID_LENGTH {
                    return Err(AgentSessionError::InvalidAgentDefaults(
                        "agent defaults need an agent id and model id of at most 256 characters",
                    ));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod test;
