//! Which models a subagent run's agent can run on its own API key, read
//! from the session funding every turn is paid through.

use agent_api_keys_core::{ModelProvider, SessionFunding};
use agent_session_core::subagent_runs::AgentKeyModels;
use macro_user_id::user_id::MacroUserIdStr;
use std::future::Future;
use std::pin::Pin;

/// [`AgentKeyModels`] over [`SessionFunding::key_provider`]: the same
/// decision a turn's funding makes, without decrypting the key.
pub(crate) struct FundingKeyModels(pub(crate) SessionFunding);

impl AgentKeyModels for FundingKeyModels {
    fn serves<'a>(
        &'a self,
        agent: bot_id::BotId,
        owner: &'a MacroUserIdStr<'static>,
        model: &'a str,
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        Box::pin(async move {
            match self.0.key_provider(Some(agent.as_uuid()), owner).await {
                Ok(None) => true,
                Ok(Some(provider)) => ModelProvider::of_model(model) == Some(provider),
                Err(error) => {
                    tracing::warn!(error = ?error, %agent, "could not read the agent's key provider");
                    false
                }
            }
        })
    }
}
