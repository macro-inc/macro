//! The gRPC client: [`AuthRpcClient`] implements [`ProviderTokens`],
//! [`AccountLinks`], [`AiBilling`], and [`TeamAgentOperations`] over the
//! authentication service's gRPC listener.
//!
//! The channel's mTLS certificate is the caller's identity. Every call
//! carries a deadline, zstd compression, the caller's trace context and an
//! `rpc.client` span via the `macro_rpc_build`-generated client stubs.

use std::time::Duration;

use macro_rpc::client::{ConnectError, Credentials, Endpoint, Idempotency, traced};
use macro_rpc::convert::required;
use tonic::transport::Channel;
use uuid::Uuid;

use crate::api::{
    AgentEnrollment, CompletedMicrosoftGrant, ComputerId, EnrollmentGeneration, FusionAuthUserId,
    GithubLink, GoogleAccessToken, IdentityProviderName, InboxGrantRelocation, LinkedEmail,
    MacroUserIdStr, MicrosoftAccessToken, MicrosoftGrantBinding, ReleasedMicrosoftGrant,
    StripeCustomerId, SubscriptionPeriod, SubscriptionScope,
};
use crate::convert;
use crate::errors::{AuthErrors, AuthRpcError};
use crate::generated as proto;
use crate::generated::{
    AccountLinksRpcClient, AiBillingRpcClient, ProviderTokensRpcClient,
    TeamAgentOperationsRpcClient,
};
use crate::server::MAX_MESSAGE_BYTES;
use crate::service::{AccountLinks, AiBilling, ProviderTokens, TeamAgentOperations};

/// How long a call takes at most unless the client is given another
/// timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(15);
/// Microsoft token calls may refresh with Microsoft first.
const MICROSOFT_TOKEN_TIMEOUT: Duration = Duration::from_secs(60);
/// Revoking asks Microsoft.
const MICROSOFT_REVOKE_TIMEOUT: Duration = Duration::from_secs(30);
/// A removal releases a computer, keys, connections, a mailbox, and a
/// repository in turn.
const AGENT_REMOVAL_TIMEOUT: Duration = Duration::from_secs(120);
/// Issuing agent enrollment mints credentials and builds the guest environment.
const AGENT_ENROLLMENT_TIMEOUT: Duration = Duration::from_secs(60);

/// How long a connect and TLS handshake may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

pub use macro_rpc::tls::InternalRpcCredentials;

/// The authentication service's internal API over gRPC.
#[derive(Clone)]
pub struct AuthRpcClient {
    tokens: ProviderTokensRpcClient,
    links: AccountLinksRpcClient,
    billing: AiBillingRpcClient,
    agents: TeamAgentOperationsRpcClient,
    timeout: Duration,
}

impl std::fmt::Debug for AuthRpcClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AuthRpcClient")
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

impl AuthRpcClient {
    /// A client of the authentication service at `url` (its
    /// `AuthServiceRpcUrl`), which must present a certificate of the CA naming
    /// `server_identity` (its `AuthServiceRpcIdentity`), presenting
    /// `credentials`. Makes no request.
    pub fn connect(
        url: &impl std::fmt::Display,
        server_identity: &impl std::fmt::Display,
        credentials: &InternalRpcCredentials,
    ) -> Result<Self, ConnectError> {
        Self::new(&Endpoint {
            url: url.to_string(),
            credentials: Credentials::CaSigned {
                ca_bundle_pem: credentials.ca_bundle_pem.clone(),
                certificate_pem: credentials.certificate_pem.clone(),
                key_pem: credentials.private_key_pem.clone(),
                server_identity: server_identity.to_string(),
            },
            connect_timeout: CONNECT_TIMEOUT,
        })
    }

    /// A client for `endpoint`, whose client certificate identifies this
    /// service. Makes no request: it connects on the first call and
    /// reconnects as needed.
    pub fn new(endpoint: &Endpoint) -> Result<Self, ConnectError> {
        Ok(Self::over_channel(macro_rpc::client::channel(endpoint)?))
    }

    /// A client over an already built `channel` (tests use an in-memory
    /// one).
    pub fn over_channel(channel: Channel) -> Self {
        let channel = traced(channel);
        Self {
            tokens: ProviderTokensRpcClient::new(channel.clone(), MAX_MESSAGE_BYTES),
            links: AccountLinksRpcClient::new(channel.clone(), MAX_MESSAGE_BYTES),
            billing: AiBillingRpcClient::new(channel.clone(), MAX_MESSAGE_BYTES),
            agents: TeamAgentOperationsRpcClient::new(channel, MAX_MESSAGE_BYTES),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// The same client with another timeout for each call that does not
    /// set its own.
    pub fn with_timeout(&self, timeout: Duration) -> Self {
        Self {
            timeout,
            ..self.clone()
        }
    }
}

impl ProviderTokens for AuthRpcClient {
    type Error = AuthRpcError;

    async fn google_access_token(
        &self,
        fusionauth_user_id: FusionAuthUserId,
        email: LinkedEmail,
    ) -> Result<GoogleAccessToken, AuthRpcError> {
        let answer = self
            .tokens
            .get_google_access_token::<AuthErrors>(
                Idempotency::Idempotent,
                self.timeout,
                proto::GetGoogleAccessTokenRequest {
                    fusionauth_user_id: fusionauth_user_id.into_inner(),
                    email: email.into_inner(),
                },
            )
            .await?;
        Ok(answer.try_into()?)
    }

    async fn microsoft_access_token(
        &self,
        binding: MicrosoftGrantBinding,
        force_refresh: bool,
    ) -> Result<MicrosoftAccessToken, AuthRpcError> {
        let answer = self
            .tokens
            .get_microsoft_access_token::<AuthErrors>(
                Idempotency::Idempotent,
                MICROSOFT_TOKEN_TIMEOUT,
                proto::GetMicrosoftAccessTokenRequest {
                    binding: Some(binding.into()),
                    force_refresh,
                },
            )
            .await?;
        Ok(convert::microsoft_token(answer.token)?)
    }

    async fn microsoft_disconnect_token(
        &self,
        binding: MicrosoftGrantBinding,
    ) -> Result<MicrosoftAccessToken, AuthRpcError> {
        let answer = self
            .tokens
            .get_microsoft_disconnect_token::<AuthErrors>(
                Idempotency::Idempotent,
                MICROSOFT_TOKEN_TIMEOUT,
                proto::GetMicrosoftDisconnectTokenRequest {
                    binding: Some(binding.into()),
                },
            )
            .await?;
        Ok(convert::microsoft_token(answer.token)?)
    }

    async fn github_link(&self, user: MacroUserIdStr<'static>) -> Result<GithubLink, AuthRpcError> {
        let answer = self
            .tokens
            .get_github_link::<AuthErrors>(
                Idempotency::Idempotent,
                self.timeout,
                proto::GetGithubLinkRequest {
                    macro_user_id: user.into(),
                },
            )
            .await?;
        Ok(answer.try_into()?)
    }
}

impl AccountLinks for AuthRpcClient {
    type Error = AuthRpcError;

    async fn remove_link(
        &self,
        fusionauth_user_id: FusionAuthUserId,
        linked_email: LinkedEmail,
        provider: IdentityProviderName,
    ) -> Result<(), AuthRpcError> {
        self.links
            .remove_link::<AuthErrors>(
                Idempotency::Once,
                self.timeout,
                proto::RemoveLinkRequest {
                    fusionauth_user_id: fusionauth_user_id.into_inner(),
                    linked_email: linked_email.into_inner(),
                    identity_provider_name: provider.into_inner(),
                },
            )
            .await?;
        Ok(())
    }

    async fn delete_github_link(
        &self,
        user: MacroUserIdStr<'static>,
        link_id: Uuid,
    ) -> Result<(), AuthRpcError> {
        self.links
            .delete_github_link::<AuthErrors>(
                Idempotency::Idempotent,
                self.timeout,
                proto::DeleteGithubLinkRequest {
                    macro_user_id: user.into(),
                    link_id: link_id.to_string(),
                },
            )
            .await?;
        Ok(())
    }

    async fn completed_microsoft_grant(
        &self,
        attempt_id: Uuid,
        owner: Uuid,
    ) -> Result<CompletedMicrosoftGrant, AuthRpcError> {
        let answer = self
            .links
            .get_completed_microsoft_grant::<AuthErrors>(
                Idempotency::Idempotent,
                self.timeout,
                proto::GetCompletedMicrosoftGrantRequest {
                    attempt_id: attempt_id.to_string(),
                    owner: owner.to_string(),
                },
            )
            .await?;
        Ok(required(answer.grant, "grant")?.try_into()?)
    }

    async fn revoke_microsoft_grant(
        &self,
        grant: ReleasedMicrosoftGrant,
    ) -> Result<(), AuthRpcError> {
        self.links
            .revoke_microsoft_grant::<AuthErrors>(
                Idempotency::Idempotent,
                MICROSOFT_REVOKE_TIMEOUT,
                proto::RevokeMicrosoftGrantRequest::from(grant),
            )
            .await?;
        Ok(())
    }

    async fn relocate_inbox_grant(
        &self,
        relocation: InboxGrantRelocation,
    ) -> Result<FusionAuthUserId, AuthRpcError> {
        let answer = self
            .links
            .relocate_inbox_grant::<AuthErrors>(
                Idempotency::Idempotent,
                self.timeout,
                proto::RelocateInboxGrantRequest::from(relocation),
            )
            .await?;
        Ok(convert::fusionauth_user_id(
            answer.shared_fusionauth_user_id,
            "shared_fusionauth_user_id",
        )?)
    }

    async fn delete_inbox_grant_user(
        &self,
        fusionauth_user_id: FusionAuthUserId,
    ) -> Result<(), AuthRpcError> {
        self.links
            .delete_inbox_grant_user::<AuthErrors>(
                Idempotency::Idempotent,
                self.timeout,
                proto::DeleteInboxGrantUserRequest {
                    fusionauth_user_id: fusionauth_user_id.into_inner(),
                },
            )
            .await?;
        Ok(())
    }
}

impl AiBilling for AuthRpcClient {
    type Error = AuthRpcError;

    async fn settle(&self, user: MacroUserIdStr<'static>) -> Result<(), AuthRpcError> {
        self.billing
            .settle::<AuthErrors>(
                Idempotency::Idempotent,
                self.timeout,
                proto::SettleRequest {
                    user_id: user.into(),
                },
            )
            .await?;
        Ok(())
    }

    async fn subscription_period(
        &self,
        customer: StripeCustomerId,
        scope: SubscriptionScope,
    ) -> Result<Option<SubscriptionPeriod>, AuthRpcError> {
        let answer = self
            .billing
            .get_subscription_period::<AuthErrors>(
                Idempotency::Idempotent,
                self.timeout,
                proto::GetSubscriptionPeriodRequest {
                    customer_id: customer.into_inner(),
                    team_id: convert::team_id(scope),
                },
            )
            .await?;
        Ok(answer.period.map(TryInto::try_into).transpose()?)
    }
}

impl TeamAgentOperations for AuthRpcClient {
    type Error = AuthRpcError;

    async fn finish_agent_removal(
        &self,
        team_id: Uuid,
        agent: MacroUserIdStr<'static>,
    ) -> Result<(), AuthRpcError> {
        self.agents
            .finish_agent_removal::<AuthErrors>(
                Idempotency::Once,
                AGENT_REMOVAL_TIMEOUT,
                proto::FinishAgentRemovalRequest {
                    team_id: team_id.to_string(),
                    agent_user_id: agent.into(),
                },
            )
            .await?;
        Ok(())
    }

    async fn issue_agent_enrollment(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> Result<Option<AgentEnrollment>, AuthRpcError> {
        let answer = self
            .agents
            .issue_agent_enrollment::<AuthErrors>(
                Idempotency::Once,
                AGENT_ENROLLMENT_TIMEOUT,
                (computer, generation).into(),
            )
            .await?;
        Ok(answer.enrollment.map(TryInto::try_into).transpose()?)
    }

    async fn redeliver_agent_enrollment(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> Result<Option<AgentEnrollment>, AuthRpcError> {
        let answer = self
            .agents
            .redeliver_agent_enrollment::<AuthErrors>(
                Idempotency::Once,
                AGENT_ENROLLMENT_TIMEOUT,
                (computer, generation).into(),
            )
            .await?;
        Ok(answer.enrollment.map(TryInto::try_into).transpose()?)
    }
}
