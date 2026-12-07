//! The gRPC client: [`AuthRpcClient`] implements [`ProviderTokens`],
//! [`AccountLinks`], [`AiBilling`] and [`TeamAgentOperations`] over the authentication service's gRPC
//! listener.
//!
//! The channel's mTLS certificate is the caller's identity. Every call
//! carries a deadline, zstd compression, the caller's trace context and a `rpc.client` span (`macro_rpc::client`).
//! Idempotent calls retry while the service cannot be reached.

use std::time::Duration;

use macro_rpc::client::{
    ConnectError, Credentials, Endpoint, Idempotency, Method, TracedChannel, traced, unary,
};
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
use crate::errors::AuthRpcError;
use crate::generated as proto;
use crate::generated::account_links_client::AccountLinksClient;
use crate::generated::ai_billing_client::AiBillingClient;
use crate::generated::provider_tokens_client::ProviderTokensClient;
use crate::generated::team_agent_operations_client::TeamAgentOperationsClient;
use crate::server::MAX_MESSAGE_BYTES;
use crate::service::{AccountLinks, AiBilling, ProviderTokens, TeamAgentOperations};

/// How long a call takes at most unless the client is given another
/// timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(15);
/// Microsoft token calls may refresh with Microsoft first.
const MICROSOFT_TOKEN_TIMEOUT: Duration = Duration::from_secs(60);
/// Revoking asks Microsoft.
const MICROSOFT_REVOKE_TIMEOUT: Duration = Duration::from_secs(30);

/// Removal waits for several separate resources to be released.
pub const AGENT_REMOVAL_TIMEOUT: Duration = Duration::from_secs(120);
/// Enrollment can mint fresh credentials before returning.
const AGENT_ENROLLMENT_TIMEOUT: Duration = Duration::from_secs(60);

const TEAM_AGENT_OPERATIONS: &str = proto::team_agent_operations_server::SERVICE_NAME;
const PROVIDER_TOKENS: &str = proto::provider_tokens_server::SERVICE_NAME;
const ACCOUNT_LINKS: &str = proto::account_links_server::SERVICE_NAME;
const AI_BILLING: &str = proto::ai_billing_server::SERVICE_NAME;

/// How long a connect and TLS handshake may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

pub use macro_rpc::tls::InternalRpcCredentials;

/// The authentication service's internal API over gRPC.
#[derive(Clone)]
pub struct AuthRpcClient {
    tokens: ProviderTokensClient<TracedChannel>,
    links: AccountLinksClient<TracedChannel>,
    billing: AiBillingClient<TracedChannel>,
    agents: TeamAgentOperationsClient<TracedChannel>,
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
        let mut tokens = ProviderTokensClient::new(channel.clone())
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES)
            .send_compressed(macro_rpc::COMPRESSION[0]);
        let mut links = AccountLinksClient::new(channel.clone())
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES)
            .send_compressed(macro_rpc::COMPRESSION[0]);
        let mut billing = AiBillingClient::new(channel.clone())
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES)
            .send_compressed(macro_rpc::COMPRESSION[0]);
        let mut agents = TeamAgentOperationsClient::new(channel)
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES)
            .send_compressed(macro_rpc::COMPRESSION[0]);
        for encoding in macro_rpc::COMPRESSION {
            tokens = tokens.accept_compressed(encoding);
            links = links.accept_compressed(encoding);
            billing = billing.accept_compressed(encoding);
            agents = agents.accept_compressed(encoding);
        }
        Self {
            tokens,
            links,
            billing,
            agents,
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

fn method(service: &'static str, method: &'static str) -> Method {
    Method { service, method }
}

impl ProviderTokens for AuthRpcClient {
    type Error = AuthRpcError;

    async fn google_access_token(
        &self,
        fusionauth_user_id: FusionAuthUserId,
        email: LinkedEmail,
    ) -> Result<GoogleAccessToken, AuthRpcError> {
        let answer = unary(
            method(PROVIDER_TOKENS, "GetGoogleAccessToken"),
            Idempotency::Idempotent,
            self.timeout,
            proto::GetGoogleAccessTokenRequest {
                fusionauth_user_id: fusionauth_user_id.into_inner(),
                email: email.into_inner(),
            },
            |request| {
                let mut client = self.tokens.clone();
                async move { client.get_google_access_token(request).await }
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
        let answer = unary(
            method(PROVIDER_TOKENS, "GetMicrosoftAccessToken"),
            Idempotency::Idempotent,
            MICROSOFT_TOKEN_TIMEOUT,
            proto::GetMicrosoftAccessTokenRequest {
                binding: Some(binding.into()),
                force_refresh,
            },
            |request| {
                let mut client = self.tokens.clone();
                async move { client.get_microsoft_access_token(request).await }
            },
        )
        .await?;
        Ok(convert::microsoft_token(answer.token)?)
    }

    async fn microsoft_disconnect_token(
        &self,
        binding: MicrosoftGrantBinding,
    ) -> Result<MicrosoftAccessToken, AuthRpcError> {
        let answer = unary(
            method(PROVIDER_TOKENS, "GetMicrosoftDisconnectToken"),
            Idempotency::Idempotent,
            MICROSOFT_TOKEN_TIMEOUT,
            proto::GetMicrosoftDisconnectTokenRequest {
                binding: Some(binding.into()),
            },
            |request| {
                let mut client = self.tokens.clone();
                async move { client.get_microsoft_disconnect_token(request).await }
            },
        )
        .await?;
        Ok(convert::microsoft_token(answer.token)?)
    }

    async fn github_link(&self, user: MacroUserIdStr<'static>) -> Result<GithubLink, AuthRpcError> {
        let answer = unary(
            method(PROVIDER_TOKENS, "GetGithubLink"),
            Idempotency::Idempotent,
            self.timeout,
            proto::GetGithubLinkRequest {
                macro_user_id: user.into(),
            },
            |request| {
                let mut client = self.tokens.clone();
                async move { client.get_github_link(request).await }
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
        unary(
            method(ACCOUNT_LINKS, "RemoveLink"),
            Idempotency::Idempotent,
            self.timeout,
            proto::RemoveLinkRequest {
                fusionauth_user_id: fusionauth_user_id.into_inner(),
                linked_email: linked_email.into_inner(),
                identity_provider_name: provider.into_inner(),
            },
            |request| {
                let mut client = self.links.clone();
                async move { client.remove_link(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn delete_github_link(&self, user: MacroUserIdStr<'static>) -> Result<(), AuthRpcError> {
        unary(
            method(ACCOUNT_LINKS, "DeleteGithubLink"),
            Idempotency::Idempotent,
            self.timeout,
            proto::DeleteGithubLinkRequest {
                macro_user_id: user.into(),
            },
            |request| {
                let mut client = self.links.clone();
                async move { client.delete_github_link(request).await }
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
        let answer = unary(
            method(ACCOUNT_LINKS, "GetCompletedMicrosoftGrant"),
            Idempotency::Idempotent,
            self.timeout,
            proto::GetCompletedMicrosoftGrantRequest {
                attempt_id: attempt_id.to_string(),
                owner: owner.to_string(),
            },
            |request| {
                let mut client = self.links.clone();
                async move { client.get_completed_microsoft_grant(request).await }
            },
        )
        .await?;
        Ok(required(answer.grant, "grant")?.try_into()?)
    }

    async fn revoke_microsoft_grant(
        &self,
        grant: ReleasedMicrosoftGrant,
    ) -> Result<(), AuthRpcError> {
        unary(
            method(ACCOUNT_LINKS, "RevokeMicrosoftGrant"),
            Idempotency::Idempotent,
            MICROSOFT_REVOKE_TIMEOUT,
            proto::RevokeMicrosoftGrantRequest::from(grant),
            |request| {
                let mut client = self.links.clone();
                async move { client.revoke_microsoft_grant(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn relocate_inbox_grant(
        &self,
        relocation: InboxGrantRelocation,
    ) -> Result<FusionAuthUserId, AuthRpcError> {
        let answer = unary(
            method(ACCOUNT_LINKS, "RelocateInboxGrant"),
            Idempotency::Idempotent,
            self.timeout,
            proto::RelocateInboxGrantRequest::from(relocation),
            |request| {
                let mut client = self.links.clone();
                async move { client.relocate_inbox_grant(request).await }
            },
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
        unary(
            method(ACCOUNT_LINKS, "DeleteInboxGrantUser"),
            Idempotency::Idempotent,
            self.timeout,
            proto::DeleteInboxGrantUserRequest {
                fusionauth_user_id: fusionauth_user_id.into_inner(),
            },
            |request| {
                let mut client = self.links.clone();
                async move { client.delete_inbox_grant_user(request).await }
            },
        )
        .await?;
        Ok(())
    }
}

impl AiBilling for AuthRpcClient {
    type Error = AuthRpcError;

    async fn settle(&self, user: MacroUserIdStr<'static>) -> Result<(), AuthRpcError> {
        unary(
            method(AI_BILLING, "Settle"),
            Idempotency::Idempotent,
            self.timeout,
            proto::SettleRequest {
                user_id: user.into(),
            },
            |request| {
                let mut client = self.billing.clone();
                async move { client.settle(request).await }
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
        let answer = unary(
            method(AI_BILLING, "GetSubscriptionPeriod"),
            Idempotency::Idempotent,
            self.timeout,
            proto::GetSubscriptionPeriodRequest {
                customer_id: customer.into_inner(),
                team_id: convert::team_id(scope),
            },
            |request| {
                let mut client = self.billing.clone();
                async move { client.get_subscription_period(request).await }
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
        unary(
            method(TEAM_AGENT_OPERATIONS, "FinishAgentRemoval"),
            Idempotency::Once,
            AGENT_REMOVAL_TIMEOUT,
            proto::FinishAgentRemovalRequest {
                team_id: team_id.to_string(),
                agent_user_id: agent.into(),
            },
            |request| {
                let mut client = self.agents.clone();
                async move { client.finish_agent_removal(request).await }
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
        let answer = unary(
            method(TEAM_AGENT_OPERATIONS, "IssueAgentEnrollment"),
            Idempotency::Once,
            AGENT_ENROLLMENT_TIMEOUT,
            (computer, generation).into(),
            |request| {
                let mut client = self.agents.clone();
                async move { client.issue_agent_enrollment(request).await }
            },
        )
        .await?;
        Ok(answer.enrollment.map(TryInto::try_into).transpose()?)
    }

    async fn redeliver_agent_enrollment(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> Result<Option<AgentEnrollment>, AuthRpcError> {
        let answer = unary(
            method(TEAM_AGENT_OPERATIONS, "RedeliverAgentEnrollment"),
            Idempotency::Once,
            AGENT_ENROLLMENT_TIMEOUT,
            (computer, generation).into(),
            |request| {
                let mut client = self.agents.clone();
                async move { client.redeliver_agent_enrollment(request).await }
            },
        )
        .await?;
        Ok(answer.enrollment.map(TryInto::try_into).transpose()?)
    }
}
