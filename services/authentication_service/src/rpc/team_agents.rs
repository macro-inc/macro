//! `TeamAgentOperations`: operator-initiated agent removals and computer
//! enrollment issuance for `agent-harness-service`.

use std::sync::Arc;

use authentication_service_rpc::api::{
    AgentEnrollment, ComputerId, EnrollmentGeneration, MacroUserIdStr,
};
use authentication_service_rpc::{ErrorCode, ErrorResponse, TeamAgentOperations};
use hosted_runtimes_core::agent::{AgentEnrollment as HostedAgentEnrollment, AgentEnrollmentError};
use team_agents_core::models::TeamAgentError;
use team_agents_core::ports::TeamAgentService;
use uuid::Uuid;

pub(crate) struct TeamAgentRpc<S>(pub Arc<S>);

impl<S: TeamAgentService> TeamAgentOperations for TeamAgentRpc<S> {
    type Error = ErrorResponse;

    #[tracing::instrument(skip_all, fields(%team_id), err)]
    async fn finish_agent_removal(
        &self,
        team_id: Uuid,
        agent: MacroUserIdStr<'static>,
    ) -> Result<(), ErrorResponse> {
        self.0
            .finish_removal(team_id, &agent)
            .await
            .map_err(|error| {
                let (code, message) = match error {
                    TeamAgentError::NotFound => (ErrorCode::NotFound, "team agent not found"),
                    TeamAgentError::ComputerBusy => {
                        (ErrorCode::ComputerBusy, "agent computer busy")
                    }
                    error => {
                        tracing::error!(kind = <&str>::from(&error), "agent removal failed");
                        (ErrorCode::Internal, "agent removal failed")
                    }
                };
                ErrorResponse::new(code, message)
            })
    }

    #[tracing::instrument(skip_all, fields(%computer, %generation), err)]
    async fn issue_agent_enrollment(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> Result<Option<AgentEnrollment>, ErrorResponse> {
        enrollment(self.0.issue_enrollment(computer, generation).await)
    }

    #[tracing::instrument(skip_all, fields(%computer, %generation), err)]
    async fn redeliver_agent_enrollment(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> Result<Option<AgentEnrollment>, ErrorResponse> {
        enrollment(self.0.redeliver_enrollment(computer, generation).await)
    }
}

fn enrollment(
    result: Result<Option<HostedAgentEnrollment>, AgentEnrollmentError>,
) -> Result<Option<AgentEnrollment>, ErrorResponse> {
    result
        .map(|enrollment| {
            enrollment.map(|enrollment| {
                AgentEnrollment::new(
                    enrollment.agent_user_id,
                    enrollment
                        .env
                        .expose()
                        .iter()
                        .map(|(key, value)| (key.as_str().to_owned(), value.clone()))
                        .collect(),
                )
            })
        })
        .map_err(|error| {
            let code = match error {
                AgentEnrollmentError::NotFound => ErrorCode::NotFound,
                AgentEnrollmentError::Unavailable | AgentEnrollmentError::IssuanceFailed => {
                    ErrorCode::Unavailable
                }
            };
            ErrorResponse::new(code, error.to_string())
        })
}
