//! The server side: [`add_services`] puts the authentication service's
//! [`ProviderTokens`], [`AccountLinks`] and [`AiBilling`] implementations on a
//! `macro_rpc` server. Only a certificate of the internal CA gets a
//! connection; each call then checks that the service its certificate names
//! may make it ([`Rpc::allows`]), and answers a bare `PERMISSION_DENIED` (no
//! domain code: a deployment fault, not the user's) otherwise. Every
//! message is converted
//! (malformed input answers `INVALID_ARGUMENT` with
//! [`ErrorCode::InvalidRequest`](crate::ErrorCode::InvalidRequest)), and every
//! [`ErrorResponse`] becomes a status carrying its code.

use std::sync::Arc;

use macro_rpc::convert::ConversionError;
use macro_rpc::error::{error_status, invalid_argument};
use macro_rpc::server::{PeerIdentity, ServerBuilder};
use tonic::{Request, Response, Status};

use crate::caller::{CallerService, Rpc};
use crate::convert;
use crate::errors::{AuthErrors, ErrorResponse};
use crate::generated as proto;
use crate::generated::account_links_server::AccountLinksServer;
use crate::generated::ai_billing_server::AiBillingServer;
use crate::generated::provider_tokens_server::ProviderTokensServer;
use crate::generated::team_agent_operations_server::TeamAgentOperationsServer;
use crate::service::{AccountLinks, AiBilling, ProviderTokens, TeamAgentOperations};

/// Largest message either side encodes or decodes. Every message is small.
pub const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

/// `$service`, a generated server, with the message limits and the
/// compression both sides use.
macro_rules! configured {
    ($service:expr) => {{
        let mut service = $service
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES);
        for encoding in macro_rpc::COMPRESSION {
            service = service
                .accept_compressed(encoding)
                .send_compressed(encoding);
        }
        service
    }};
}

/// Serve `tokens`, `links` and `billing` on `server` (with the proto's
/// descriptors, for reflection).
pub fn add_services<Tokens, Links, Billing>(
    server: ServerBuilder,
    tokens: Arc<Tokens>,
    links: Arc<Links>,
    billing: Arc<Billing>,
) -> ServerBuilder
where
    Tokens: ProviderTokens<Error = ErrorResponse>,
    Links: AccountLinks<Error = ErrorResponse>,
    Billing: AiBilling<Error = ErrorResponse>,
{
    server
        .add_service(configured!(ProviderTokensServer::new(Adapter {
            inner: tokens,
        })))
        .add_service(configured!(AccountLinksServer::new(Adapter {
            inner: links,
        })))
        .add_service(configured!(AiBillingServer::new(Adapter {
            inner: billing,
        })))
        .descriptor_set(crate::generated::FILE_DESCRIPTOR_SET)
}

/// Add the harness-only team agent operations to the internal server built
/// with [`add_services`], which registers the shared reflection descriptors.
pub fn add_team_agent_operations<Agents>(
    server: ServerBuilder,
    agents: Arc<Agents>,
) -> ServerBuilder
where
    Agents: TeamAgentOperations<Error = ErrorResponse>,
{
    server.add_service(configured!(TeamAgentOperationsServer::new(Adapter {
        inner: agents,
    })))
}

fn status(error: ErrorResponse) -> Status {
    error_status::<AuthErrors>(error.code, error.message)
}

/// Refuse `request` unless its connection's certificate names a service
/// that may make `rpc`.
fn authorize<Message>(request: &Request<Message>, rpc: Rpc) -> Result<(), Status> {
    let Some(peer) = PeerIdentity::of(request) else {
        return Err(refused(rpc, "the connection names no caller"));
    };
    let caller = CallerService::from_identity(peer.as_str()).map_err(|unknown| {
        tracing::warn!(identity = %peer.as_str(), rpc = <&str>::from(rpc), "unknown rpc caller");
        refused(rpc, &unknown.to_string())
    })?;
    if !rpc.allows(caller) {
        tracing::warn!(
            caller = <&str>::from(caller),
            rpc = <&str>::from(rpc),
            "rpc caller not allowed"
        );
        return Err(refused(
            rpc,
            &format!("{} may not call it", <&str>::from(caller)),
        ));
    }
    Ok(())
}

/// A refused caller is a deployment fault (a certificate or a policy row),
/// never the user's: it carries no domain code, so callers see a plain
/// status and never read it as a grant the user must renew.
fn refused(rpc: Rpc, why: &str) -> Status {
    Status::permission_denied(format!("{}: {why}", <&str>::from(rpc)))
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
        authorize(&request, Rpc::GetGoogleAccessToken)?;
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
        authorize(&request, Rpc::GetMicrosoftAccessToken)?;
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
        authorize(&request, Rpc::GetMicrosoftDisconnectToken)?;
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
        authorize(&request, Rpc::GetGithubLink)?;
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
        authorize(&request, Rpc::RemoveLink)?;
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
        authorize(&request, Rpc::DeleteGithubLink)?;
        let request = request.into_inner();
        let user =
            convert::macro_user_id(&request.macro_user_id, "macro_user_id").map_err(malformed)?;
        self.inner.delete_github_link(user).await.map_err(status)?;
        Ok(Response::new(proto::DeleteGithubLinkResponse {}))
    }

    async fn get_completed_microsoft_grant(
        &self,
        request: Request<proto::GetCompletedMicrosoftGrantRequest>,
    ) -> Result<Response<proto::GetCompletedMicrosoftGrantResponse>, Status> {
        authorize(&request, Rpc::GetCompletedMicrosoftGrant)?;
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
        authorize(&request, Rpc::RevokeMicrosoftGrant)?;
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
        authorize(&request, Rpc::RelocateInboxGrant)?;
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
        authorize(&request, Rpc::DeleteInboxGrantUser)?;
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
        authorize(&request, Rpc::Settle)?;
        let request = request.into_inner();
        let user = convert::macro_user_id(&request.user_id, "user_id").map_err(malformed)?;
        self.inner.settle(user).await.map_err(status)?;
        Ok(Response::new(proto::SettleResponse {}))
    }

    async fn get_subscription_period(
        &self,
        request: Request<proto::GetSubscriptionPeriodRequest>,
    ) -> Result<Response<proto::GetSubscriptionPeriodResponse>, Status> {
        authorize(&request, Rpc::GetSubscriptionPeriod)?;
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
        authorize(&request, Rpc::FinishAgentRemoval)?;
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
        authorize(&request, Rpc::IssueAgentEnrollment)?;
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
        authorize(&request, Rpc::RedeliverAgentEnrollment)?;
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
