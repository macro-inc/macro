//! The server side: [`add_services`] puts the authentication service's
//! [`ProviderTokens`], [`AccountLinks`], [`AiBilling`], and
//! [`TeamAgentOperations`] implementations on a `macro_rpc` server.
//!
//! Only a certificate of the internal CA gets a connection; the generated
//! `Authorized<Service>` wrappers enforce [`crate::caller::policy`] before any
//! handler runs and answer a bare `PERMISSION_DENIED` (no domain `ErrorInfo`)
//! otherwise. Every message is converted (malformed input answers
//! `INVALID_ARGUMENT` with [`ErrorCode::InvalidRequest`](crate::ErrorCode::InvalidRequest)),
//! and every [`ErrorResponse`] becomes a status carrying its code.

use std::sync::Arc;

use macro_rpc::convert::ConversionError;
use macro_rpc::error::{error_status, invalid_argument};
use macro_rpc::server::ServerBuilder;
use tonic::{Request, Response, Status};

use crate::caller;
use crate::convert;
use crate::errors::{AuthErrors, ErrorResponse};
use crate::generated as proto;
use crate::generated::{
    AuthorizedAccountLinks, AuthorizedAiBilling, AuthorizedProviderTokens,
    AuthorizedTeamAgentOperations,
};
use crate::service::{AccountLinks, AiBilling, ProviderTokens, TeamAgentOperations};

/// Largest message either side encodes or decodes. Every message is small.
pub const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

/// Serve `tokens`, `links`, `billing`, and `agents` on `server` (with the
/// proto's descriptors, for reflection).
pub fn add_services<Tokens, Links, Billing, Agents>(
    server: ServerBuilder,
    tokens: Arc<Tokens>,
    links: Arc<Links>,
    billing: Arc<Billing>,
    agents: Arc<Agents>,
) -> ServerBuilder
where
    Tokens: ProviderTokens<Error = ErrorResponse>,
    Links: AccountLinks<Error = ErrorResponse>,
    Billing: AiBilling<Error = ErrorResponse>,
    Agents: TeamAgentOperations<Error = ErrorResponse>,
{
    let policy = caller::policy();
    server
        .add_service(
            AuthorizedProviderTokens::new(Adapter { inner: tokens }, policy)
                .into_server(MAX_MESSAGE_BYTES),
        )
        .add_service(
            AuthorizedAccountLinks::new(Adapter { inner: links }, policy)
                .into_server(MAX_MESSAGE_BYTES),
        )
        .add_service(
            AuthorizedAiBilling::new(Adapter { inner: billing }, policy)
                .into_server(MAX_MESSAGE_BYTES),
        )
        .add_service(
            AuthorizedTeamAgentOperations::new(Adapter { inner: agents }, policy)
                .into_server(MAX_MESSAGE_BYTES),
        )
        .descriptor_set(proto::FILE_DESCRIPTOR_SET)
}

fn status(error: ErrorResponse) -> Status {
    error_status::<AuthErrors>(error.code, error.message)
}

fn malformed(error: ConversionError) -> Status {
    invalid_argument::<AuthErrors>(&error)
}

/// A generated server's adapter to one trait.
struct Adapter<Inner> {
    inner: Arc<Inner>,
}

#[tonic::async_trait]
impl<Tokens> proto::provider_tokens_server::ProviderTokens for Adapter<Tokens>
where
    Tokens: ProviderTokens<Error = ErrorResponse>,
{
    async fn get_google_access_token(
        &self,
        request: Request<proto::GetGoogleAccessTokenRequest>,
    ) -> Result<Response<proto::GetGoogleAccessTokenResponse>, Status> {
        let request = request.into_inner();
        let fusionauth_user_id =
            convert::fusionauth_user_id(request.fusionauth_user_id, "fusionauth_user_id")
                .map_err(malformed)?;
        let email = convert::linked_email(request.email, "email").map_err(malformed)?;
        let token = self
            .inner
            .google_access_token(fusionauth_user_id, email)
            .await
            .map_err(status)?;
        Ok(Response::new(token.into()))
    }

    async fn get_microsoft_access_token(
        &self,
        request: Request<proto::GetMicrosoftAccessTokenRequest>,
    ) -> Result<Response<proto::GetMicrosoftAccessTokenResponse>, Status> {
        let request = request.into_inner();
        let binding = convert::binding(request.binding).map_err(malformed)?;
        let token = self
            .inner
            .microsoft_access_token(binding, request.force_refresh)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::GetMicrosoftAccessTokenResponse {
            token: Some(token.into()),
        }))
    }

    async fn get_microsoft_disconnect_token(
        &self,
        request: Request<proto::GetMicrosoftDisconnectTokenRequest>,
    ) -> Result<Response<proto::GetMicrosoftDisconnectTokenResponse>, Status> {
        let request = request.into_inner();
        let binding = convert::binding(request.binding).map_err(malformed)?;
        let token = self
            .inner
            .microsoft_disconnect_token(binding)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::GetMicrosoftDisconnectTokenResponse {
            token: Some(token.into()),
        }))
    }

    async fn get_github_link(
        &self,
        request: Request<proto::GetGithubLinkRequest>,
    ) -> Result<Response<proto::GetGithubLinkResponse>, Status> {
        let request = request.into_inner();
        let user =
            convert::macro_user_id(&request.macro_user_id, "macro_user_id").map_err(malformed)?;
        let link = self.inner.github_link(user).await.map_err(status)?;
        Ok(Response::new(link.into()))
    }
}

#[tonic::async_trait]
impl<Links> proto::account_links_server::AccountLinks for Adapter<Links>
where
    Links: AccountLinks<Error = ErrorResponse>,
{
    async fn remove_link(
        &self,
        request: Request<proto::RemoveLinkRequest>,
    ) -> Result<Response<proto::RemoveLinkResponse>, Status> {
        let request = request.into_inner();
        let fusionauth_user_id =
            convert::fusionauth_user_id(request.fusionauth_user_id, "fusionauth_user_id")
                .map_err(malformed)?;
        let linked_email =
            convert::linked_email(request.linked_email, "linked_email").map_err(malformed)?;
        let provider =
            convert::identity_provider_name(request.identity_provider_name).map_err(malformed)?;
        self.inner
            .remove_link(fusionauth_user_id, linked_email, provider)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::RemoveLinkResponse {}))
    }

    async fn delete_github_link(
        &self,
        request: Request<proto::DeleteGithubLinkRequest>,
    ) -> Result<Response<proto::DeleteGithubLinkResponse>, Status> {
        let request = request.into_inner();
        let user =
            convert::macro_user_id(&request.macro_user_id, "macro_user_id").map_err(malformed)?;
        let link_id = convert::uuid(&request.link_id, "link_id").map_err(malformed)?;
        self.inner
            .delete_github_link(user, link_id)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::DeleteGithubLinkResponse {}))
    }

    async fn get_completed_microsoft_grant(
        &self,
        request: Request<proto::GetCompletedMicrosoftGrantRequest>,
    ) -> Result<Response<proto::GetCompletedMicrosoftGrantResponse>, Status> {
        let request = request.into_inner();
        let attempt_id = convert::uuid(&request.attempt_id, "attempt_id").map_err(malformed)?;
        let owner = convert::uuid(&request.owner, "owner").map_err(malformed)?;
        let grant = self
            .inner
            .completed_microsoft_grant(attempt_id, owner)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::GetCompletedMicrosoftGrantResponse {
            grant: Some(grant.into()),
        }))
    }

    async fn revoke_microsoft_grant(
        &self,
        request: Request<proto::RevokeMicrosoftGrantRequest>,
    ) -> Result<Response<proto::RevokeMicrosoftGrantResponse>, Status> {
        let grant = request.into_inner().try_into().map_err(malformed)?;
        self.inner
            .revoke_microsoft_grant(grant)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::RevokeMicrosoftGrantResponse {}))
    }

    async fn relocate_inbox_grant(
        &self,
        request: Request<proto::RelocateInboxGrantRequest>,
    ) -> Result<Response<proto::RelocateInboxGrantResponse>, Status> {
        let relocation = request.into_inner().try_into().map_err(malformed)?;
        let shared = self
            .inner
            .relocate_inbox_grant(relocation)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::RelocateInboxGrantResponse {
            shared_fusionauth_user_id: shared.into_inner(),
        }))
    }

    async fn delete_inbox_grant_user(
        &self,
        request: Request<proto::DeleteInboxGrantUserRequest>,
    ) -> Result<Response<proto::DeleteInboxGrantUserResponse>, Status> {
        let request = request.into_inner();
        let fusionauth_user_id =
            convert::fusionauth_user_id(request.fusionauth_user_id, "fusionauth_user_id")
                .map_err(malformed)?;
        self.inner
            .delete_inbox_grant_user(fusionauth_user_id)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::DeleteInboxGrantUserResponse {}))
    }
}

#[tonic::async_trait]
impl<Billing> proto::ai_billing_server::AiBilling for Adapter<Billing>
where
    Billing: AiBilling<Error = ErrorResponse>,
{
    async fn settle(
        &self,
        request: Request<proto::SettleRequest>,
    ) -> Result<Response<proto::SettleResponse>, Status> {
        let request = request.into_inner();
        let user = convert::macro_user_id(&request.user_id, "user_id").map_err(malformed)?;
        self.inner.settle(user).await.map_err(status)?;
        Ok(Response::new(proto::SettleResponse {}))
    }

    async fn get_subscription_period(
        &self,
        request: Request<proto::GetSubscriptionPeriodRequest>,
    ) -> Result<Response<proto::GetSubscriptionPeriodResponse>, Status> {
        let request = request.into_inner();
        let customer = convert::stripe_customer_id(request.customer_id).map_err(malformed)?;
        let scope = convert::scope(request.team_id.as_deref()).map_err(malformed)?;
        let period = self
            .inner
            .subscription_period(customer, scope)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::GetSubscriptionPeriodResponse {
            period: period.map(Into::into),
        }))
    }
}

#[tonic::async_trait]
impl<Agents> proto::team_agent_operations_server::TeamAgentOperations for Adapter<Agents>
where
    Agents: TeamAgentOperations<Error = ErrorResponse>,
{
    async fn finish_agent_removal(
        &self,
        request: Request<proto::FinishAgentRemovalRequest>,
    ) -> Result<Response<proto::FinishAgentRemovalResponse>, Status> {
        let (team_id, agent) = convert::removal_request(request.into_inner()).map_err(malformed)?;
        self.inner
            .finish_agent_removal(team_id, agent)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::FinishAgentRemovalResponse {}))
    }

    async fn issue_agent_enrollment(
        &self,
        request: Request<proto::AgentEnrollmentRequest>,
    ) -> Result<Response<proto::AgentEnrollmentResponse>, Status> {
        let (computer, generation) = request.into_inner().try_into().map_err(malformed)?;
        let enrollment = self
            .inner
            .issue_agent_enrollment(computer, generation)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::AgentEnrollmentResponse {
            enrollment: enrollment.map(Into::into),
        }))
    }

    async fn redeliver_agent_enrollment(
        &self,
        request: Request<proto::AgentEnrollmentRequest>,
    ) -> Result<Response<proto::AgentEnrollmentResponse>, Status> {
        let (computer, generation) = request.into_inner().try_into().map_err(malformed)?;
        let enrollment = self
            .inner
            .redeliver_agent_enrollment(computer, generation)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::AgentEnrollmentResponse {
            enrollment: enrollment.map(Into::into),
        }))
    }
}
