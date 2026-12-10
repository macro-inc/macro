//! Finish agent teammate removals in authentication_service, which owns the
//! agent account and releases its computer, keys, connections and repository.

use authentication_service_rpc::client::AuthRpcClient;
use authentication_service_rpc::{AuthRpcError, ErrorCode, TeamAgentOperations};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use team_agents_core::agent_admin::AgentRemovals;
use team_agents_core::models::TeamAgentError;
use uuid::Uuid;

#[cfg(test)]
mod test;

pub(crate) struct AuthAgentRemovals(pub AuthRpcClient);

impl AgentRemovals for AuthAgentRemovals {
    #[tracing::instrument(name = "team_agents.operator_removal", skip_all, fields(%team_id), err)]
    async fn finish_removal(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        self.0
            .finish_agent_removal(team_id, agent.clone().into_owned())
            .await
            .map_err(refusal)
    }
}

fn refusal(error: AuthRpcError) -> TeamAgentError {
    match error.code() {
        Some(ErrorCode::NotFound) => TeamAgentError::NotFound,
        Some(ErrorCode::ComputerBusy) => TeamAgentError::ComputerBusy,
        _ => TeamAgentError::Internal(rootcause::report!(
            "auth removal RPC answered {:?}",
            error.grpc_code()
        )),
    }
}
