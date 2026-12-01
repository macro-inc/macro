//! `crates/brain_gateway`'s ports, adapted to this service: agents are
//! checked by the same [`BrainAccess`] every `/brain/*` route shares (held
//! while a person drives the agent's computer).

use brain_gateway::domain::models::BrainCaller;
use brain_gateway::domain::ports::{BrainCallers, CallerRefusal};

use crate::anthropic_gateway::brain::{BrainAccess, BrainRefusal};

/// Agents checked by [`BrainAccess`].
pub(crate) struct AccessCallers(pub(crate) BrainAccess);

impl BrainCallers for AccessCallers {
    async fn authorize(&self, key: &str) -> Result<BrainCaller, CallerRefusal> {
        let brain = self
            .0
            .authorize_key(key)
            .await
            .map_err(|refusal| match refusal {
                BrainRefusal::Unauthenticated => CallerRefusal::Unauthenticated,
                BrainRefusal::Forbidden => CallerRefusal::Forbidden,
                BrainRefusal::Unavailable => CallerRefusal::Unavailable,
                BrainRefusal::Held { retry_after } => CallerRefusal::Held { retry_after },
            })?;
        Ok(BrainCaller {
            telemetry_id: agent_credentials::telemetry_id(brain.user_id.as_ref()),
            agent: brain.user_id,
            team_id: brain.team_id,
        })
    }
}
