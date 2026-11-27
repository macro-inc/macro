//! Production-default agent directory until the agent platform supplies the
//! authoritative adapter.
use async_trait::async_trait;
use passwords_core::{
    agent::{DirectoryAgent, ports::AgentDirectory},
    models::Error,
};

/// Admits nobody: with the agent flags on, every agent call is `invalid_agent`.
pub struct NoAgents;

#[async_trait]
impl AgentDirectory for NoAgents {
    async fn resolve(
        &self,
        _: &macro_user_id::user_id::MacroUserIdStr<'_>,
    ) -> Result<Option<DirectoryAgent>, Error> {
        Ok(None)
    }
}
