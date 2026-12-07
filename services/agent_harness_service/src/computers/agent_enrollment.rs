//! The agent part of an agent teammate computer's enrollment, issued by
//! authentication_service, which owns the agent's account and credentials.

use authentication_service_rpc::api::AgentEnrollment as RpcEnrollment;
use authentication_service_rpc::client::AuthRpcClient;
use authentication_service_rpc::{AuthRpcError, ErrorCode, TeamAgentOperations};
use hosted_runtimes_core::agent::{
    AgentEnrollment, AgentEnrollmentError, AgentEnrollmentFuture, AgentEnrollmentSource, AgentEnv,
    AgentEnvKey,
};
use hosted_runtimes_core::enrollment::EnrollmentGeneration;
use hosted_runtimes_core::ids::ComputerId;
use tracing::Instrument;

#[cfg(test)]
mod test;

pub(crate) struct AuthAgentEnrollment(pub AuthRpcClient);

impl AgentEnrollmentSource for AuthAgentEnrollment {
    fn issue(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> AgentEnrollmentFuture<'_> {
        let span = tracing::info_span!(
            "computers.agent_enrollment.issue",
            %computer,
            generation = generation.get()
        );
        Box::pin(
            async move {
                self.0
                    .issue_agent_enrollment(computer, generation)
                    .await
                    .map_err(issuance_error)?
                    .map(guest_enrollment)
                    .transpose()
            }
            .instrument(span),
        )
    }

    fn redeliver(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> AgentEnrollmentFuture<'_> {
        let span = tracing::info_span!(
            "computers.agent_enrollment.redeliver",
            %computer,
            generation = generation.get()
        );
        Box::pin(
            async move {
                self.0
                    .redeliver_agent_enrollment(computer, generation)
                    .await
                    .map_err(issuance_error)?
                    .map(guest_enrollment)
                    .transpose()
            }
            .instrument(span),
        )
    }
}

fn issuance_error(error: AuthRpcError) -> AgentEnrollmentError {
    match error.code() {
        Some(ErrorCode::NotFound) => AgentEnrollmentError::NotFound,
        _ => AgentEnrollmentError::IssuanceFailed,
    }
}

/// Validate the environment again at the guest boundary before it can be
/// written by the runtime.
fn guest_enrollment(enrollment: RpcEnrollment) -> Result<AgentEnrollment, AgentEnrollmentError> {
    let values = enrollment
        .environment()
        .iter()
        .map(|(key, value)| AgentEnvKey::new(key.as_str()).map(|key| (key, value)))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AgentEnrollmentError::IssuanceFailed)?;
    let env = AgentEnv::new(
        values
            .into_iter()
            .map(|(key, value)| (key, value.clone()))
            .collect(),
    )
    .map_err(|_| AgentEnrollmentError::IssuanceFailed)?;

    Ok(AgentEnrollment {
        agent_user_id: enrollment.agent_user_id.clone(),
        env,
    })
}
