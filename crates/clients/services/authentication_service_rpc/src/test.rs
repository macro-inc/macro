//! The SDK client against the real server stack (`macro_rpc`'s server) over
//! an in-memory connection, backed by a fake authentication service: every
//! call answers over the wire what the fake answers directly, errors keep
//! their code, and a request the client never sends is refused.

use std::sync::{Arc, Mutex};

use hyper_util::rt::TokioIo;
use macro_rpc::error::RpcError;
use macro_rpc::server::{PeerIdentity, ServerBuilder, ServerSettings};
use pretty_assertions::assert_eq;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

use crate::api::{
    AgentEnrollment, CompletedMicrosoftGrant, ComputerId, EnrollmentGeneration, FusionAuthUserId,
    GithubAccessToken, GithubLink, GoogleAccessToken, IdentityProviderName, InboxGrantRelocation,
    LinkedEmail, MacroUserIdStr, MicrosoftAccessToken, MicrosoftGrantBinding,
    ReleasedMicrosoftGrant, StripeCustomerId, SubscriptionPeriod, SubscriptionScope,
};
use crate::client::AuthRpcClient;
use crate::errors::{ErrorCode, ErrorResponse};
use crate::service::{AccountLinks, AiBilling, ProviderTokens, TeamAgentOperations};

const LINK: &str = "0195f1a2-0000-7000-8000-000000000001";
const OWNER: &str = "0195f1a2-0000-7000-8000-000000000002";
const LINKED_USER: &str = "macro|ada@example.com";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(id.to_owned()).unwrap()
}

fn grant() -> CompletedMicrosoftGrant {
    CompletedMicrosoftGrant {
        calendar_requested: false,
        grant_id: LINK.parse().unwrap(),
        generation: 3,
        owner: OWNER.parse().unwrap(),
        email: "ada@example.com".to_owned(),
        tenant_id: "tenant".to_owned(),
        mailbox_id: "mailbox".to_owned(),
        scopes: vec!["Mail.ReadWrite".to_owned()],
    }
}

fn period() -> SubscriptionPeriod {
    SubscriptionPeriod {
        start: "2026-11-01T00:00:00Z".parse().unwrap(),
        end: "2026-12-01T00:00:00Z".parse().unwrap(),
    }
}

/// What the fake was asked, in order.
#[derive(Default)]
struct FakeAuth {
    calls: Mutex<Vec<String>>,
}

impl FakeAuth {
    fn record(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl ProviderTokens for FakeAuth {
    type Error = ErrorResponse;

    async fn google_access_token(
        &self,
        fusionauth_user_id: FusionAuthUserId,
        email: LinkedEmail,
    ) -> Result<GoogleAccessToken, ErrorResponse> {
        self.record(format!("google {fusionauth_user_id} {email}"));
        match fusionauth_user_id.as_str() {
            "refused" => Err(ErrorResponse::new(ErrorCode::Forbidden, "grant revoked")),
            _ => Ok(GoogleAccessToken {
                access_token: "ya29".to_owned(),
            }),
        }
    }

    async fn microsoft_access_token(
        &self,
        binding: MicrosoftGrantBinding,
        force_refresh: bool,
    ) -> Result<MicrosoftAccessToken, ErrorResponse> {
        self.record(format!(
            "microsoft {} {} {} {force_refresh}",
            binding.link_id, binding.generation, binding.sync_generation
        ));
        if binding.generation == 0 {
            return Err(ErrorResponse::new(
                ErrorCode::ReauthorizationRequired,
                "grant gone",
            ));
        }
        Ok(MicrosoftAccessToken {
            access_token: "eyJ0".to_owned(),
            scopes: vec!["Mail.ReadWrite".to_owned()],
            cached: Some(!force_refresh),
        })
    }

    async fn microsoft_disconnect_token(
        &self,
        binding: MicrosoftGrantBinding,
    ) -> Result<MicrosoftAccessToken, ErrorResponse> {
        self.record(format!("disconnect {}", binding.link_id));
        Ok(MicrosoftAccessToken {
            access_token: "eyJ1".to_owned(),
            scopes: Vec::new(),
            cached: None,
        })
    }

    async fn github_link(
        &self,
        user: MacroUserIdStr<'static>,
    ) -> Result<GithubLink, ErrorResponse> {
        self.record(format!("github {user}"));
        Ok(match user.as_ref() {
            LINKED_USER => GithubLink::Linked(GithubAccessToken {
                access_token: "gho".to_owned(),
            }),
            "macro|stale@example.com" => GithubLink::ReauthenticationRequired,
            _ => GithubLink::NotLinked,
        })
    }
}

impl AccountLinks for FakeAuth {
    type Error = ErrorResponse;

    async fn remove_link(
        &self,
        fusionauth_user_id: FusionAuthUserId,
        linked_email: LinkedEmail,
        provider: IdentityProviderName,
    ) -> Result<(), ErrorResponse> {
        self.record(format!(
            "remove {fusionauth_user_id} {linked_email} {provider}"
        ));
        Ok(())
    }

    async fn delete_github_link(&self, user: MacroUserIdStr<'static>) -> Result<(), ErrorResponse> {
        self.record(format!("unlink github {user}"));
        Ok(())
    }

    async fn completed_microsoft_grant(
        &self,
        attempt_id: Uuid,
        owner: Uuid,
    ) -> Result<CompletedMicrosoftGrant, ErrorResponse> {
        self.record(format!("grant {attempt_id} {owner}"));
        if owner.to_string() != OWNER {
            return Err(ErrorResponse::new(ErrorCode::Forbidden, "not the owner"));
        }
        Ok(grant())
    }

    async fn revoke_microsoft_grant(
        &self,
        grant: ReleasedMicrosoftGrant,
    ) -> Result<(), ErrorResponse> {
        self.record(format!(
            "revoke {} {} {}",
            grant.grant_id, grant.generation, grant.owner
        ));
        Ok(())
    }

    async fn relocate_inbox_grant(
        &self,
        relocation: InboxGrantRelocation,
    ) -> Result<FusionAuthUserId, ErrorResponse> {
        self.record(format!(
            "relocate {} {} {:?}",
            relocation.email,
            relocation.owner_fusionauth_user_id,
            relocation
                .desired_user_id
                .as_ref()
                .map(FusionAuthUserId::as_str)
        ));
        Ok(relocation
            .desired_user_id
            .unwrap_or(FusionAuthUserId::try_new("picked").unwrap()))
    }

    async fn delete_inbox_grant_user(
        &self,
        fusionauth_user_id: FusionAuthUserId,
    ) -> Result<(), ErrorResponse> {
        self.record(format!("delete user {fusionauth_user_id}"));
        match fusionauth_user_id.as_str() {
            "active" => Err(ErrorResponse::new(ErrorCode::Conflict, "user is active")),
            _ => Ok(()),
        }
    }
}

impl AiBilling for FakeAuth {
    type Error = ErrorResponse;

    async fn settle(&self, user: MacroUserIdStr<'static>) -> Result<(), ErrorResponse> {
        self.record(format!("settle {user}"));
        Ok(())
    }

    async fn subscription_period(
        &self,
        customer: StripeCustomerId,
        scope: SubscriptionScope,
    ) -> Result<Option<SubscriptionPeriod>, ErrorResponse> {
        self.record(format!("period {customer} {scope:?}"));
        Ok(match scope {
            SubscriptionScope::Personal => Some(period()),
            SubscriptionScope::Team { .. } => None,
        })
    }
}

const EMAIL: &str = "spiffe://macro.com/local/email-service";
const HARNESS: &str = "spiffe://macro.com/local/agent-harness-service";

/// A client of `auth` over an in-memory connection whose certificate named
/// `identity` (none: a connection that established no caller), and the raw
/// channel for calls the SDK never makes.
async fn connect(
    auth: Arc<FakeAuth>,
    identity: Option<&str>,
) -> (AuthRpcClient, tonic::transport::Channel) {
    let server = crate::server::add_services(
        ServerBuilder::new(ServerSettings::default()),
        Arc::clone(&auth),
        Arc::clone(&auth),
        Arc::clone(&auth),
    );
    let server = crate::server::add_team_agent_operations(server, auth)
        .build()
        .await
        .unwrap();
    let (client_io, server_io) = tokio::io::duplex(1024 * 1024);
    let peer = identity.map(PeerIdentity::new);
    tokio::spawn(async move {
        server
            .serve_connection_from(
                server_io,
                peer,
                TaskTracker::new(),
                CancellationToken::new(),
            )
            .await
    });

    let mut client_io = Some(client_io);
    let channel = tonic::transport::Endpoint::from_static("http://in-process")
        .connect_with_connector(tower::service_fn(move |_| {
            let io = client_io.take();
            async move {
                io.map(TokioIo::new)
                    .ok_or(std::io::Error::other("one connection"))
            }
        }))
        .await
        .unwrap();
    (AuthRpcClient::over_channel(channel.clone()), channel)
}

fn code<Value: std::fmt::Debug>(result: Result<Value, crate::AuthRpcError>) -> Option<ErrorCode> {
    result.unwrap_err().code()
}

#[tokio::test]
async fn every_token_call_answers_over_the_wire_what_the_service_answers() {
    let auth = Arc::new(FakeAuth::default());
    let (client, _) = connect(Arc::clone(&auth), Some(EMAIL)).await;
    let (harness, _) = connect(Arc::clone(&auth), Some(HARNESS)).await;
    let binding = MicrosoftGrantBinding {
        link_id: LINK.parse().unwrap(),
        generation: 2,
        sync_generation: 5,
    };

    let google = client
        .google_access_token(
            FusionAuthUserId::try_new("fa-1").unwrap(),
            LinkedEmail::try_new("Ada@Example.com").unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(google.access_token, "ya29");
    let microsoft = client.microsoft_access_token(binding, true).await.unwrap();
    assert_eq!(
        (microsoft.access_token.as_str(), microsoft.cached),
        ("eyJ0", Some(false))
    );
    let disconnect = client.microsoft_disconnect_token(binding).await.unwrap();
    assert_eq!(
        (disconnect.access_token.as_str(), disconnect.cached),
        ("eyJ1", None)
    );
    assert!(matches!(
        harness.github_link(user(LINKED_USER)).await.unwrap(),
        GithubLink::Linked(token) if token.access_token == "gho"
    ));
    assert!(matches!(
        harness
            .github_link(user("macro|stale@example.com"))
            .await
            .unwrap(),
        GithubLink::ReauthenticationRequired
    ));
    assert!(matches!(
        harness
            .github_link(user("macro|new@example.com"))
            .await
            .unwrap(),
        GithubLink::NotLinked
    ));

    assert_eq!(
        auth.calls(),
        [
            "google fa-1 Ada@Example.com".to_owned(),
            format!("microsoft {LINK} 2 5 true"),
            format!("disconnect {LINK}"),
            format!("github {LINKED_USER}"),
            "github macro|stale@example.com".to_owned(),
            "github macro|new@example.com".to_owned(),
        ]
    );
}

#[tokio::test]
async fn every_link_and_billing_call_answers_over_the_wire_what_the_service_answers() {
    let auth = Arc::new(FakeAuth::default());
    let (client, _) = connect(Arc::clone(&auth), Some(EMAIL)).await;
    let (harness, _) = connect(Arc::clone(&auth), Some(HARNESS)).await;
    let owner: Uuid = OWNER.parse().unwrap();
    let attempt: Uuid = LINK.parse().unwrap();

    client
        .remove_link(
            FusionAuthUserId::try_new("fa-1").unwrap(),
            LinkedEmail::try_new("ada@example.com").unwrap(),
            IdentityProviderName::try_new("google_gmail").unwrap(),
        )
        .await
        .unwrap();
    harness.delete_github_link(user(LINKED_USER)).await.unwrap();
    assert_eq!(
        client
            .completed_microsoft_grant(attempt, owner)
            .await
            .unwrap(),
        grant()
    );
    client
        .revoke_microsoft_grant(ReleasedMicrosoftGrant {
            grant_id: attempt,
            generation: 3,
            owner: LINKED_USER.to_owned(),
        })
        .await
        .unwrap();
    let shared = client
        .relocate_inbox_grant(InboxGrantRelocation {
            email: LinkedEmail::try_new("team@example.com").unwrap(),
            owner_fusionauth_user_id: FusionAuthUserId::try_new("fa-1").unwrap(),
            desired_user_id: None,
        })
        .await
        .unwrap();
    assert_eq!(shared.as_str(), "picked");
    client
        .delete_inbox_grant_user(FusionAuthUserId::try_new("stub").unwrap())
        .await
        .unwrap();
    harness.settle(user(LINKED_USER)).await.unwrap();
    let customer = StripeCustomerId::try_new("cus_1").unwrap();
    assert_eq!(
        harness
            .subscription_period(customer.clone(), SubscriptionScope::Personal)
            .await
            .unwrap(),
        Some(period())
    );
    assert_eq!(
        harness
            .subscription_period(customer, SubscriptionScope::Team { team_id: owner })
            .await
            .unwrap(),
        None
    );

    assert_eq!(
        auth.calls(),
        [
            "remove fa-1 ada@example.com google_gmail".to_owned(),
            format!("unlink github {LINKED_USER}"),
            format!("grant {attempt} {owner}"),
            format!("revoke {attempt} 3 {LINKED_USER}"),
            "relocate team@example.com fa-1 None".to_owned(),
            "delete user stub".to_owned(),
            format!("settle {LINKED_USER}"),
            "period cus_1 Personal".to_owned(),
            format!("period cus_1 Team {{ team_id: {owner} }}"),
        ]
    );
}

#[tokio::test]
async fn a_service_error_reaches_the_caller_with_its_code() {
    let (client, _) = connect(Arc::new(FakeAuth::default()), Some(EMAIL)).await;

    assert_eq!(
        code(
            client
                .google_access_token(
                    FusionAuthUserId::try_new("refused").unwrap(),
                    LinkedEmail::try_new("ada@example.com").unwrap(),
                )
                .await
        ),
        Some(ErrorCode::Forbidden)
    );
    let gone = MicrosoftGrantBinding {
        link_id: LINK.parse().unwrap(),
        generation: 0,
        sync_generation: 0,
    };
    assert_eq!(
        code(client.microsoft_access_token(gone, false).await.map(|_| ())),
        Some(ErrorCode::ReauthorizationRequired)
    );
    assert_eq!(
        code(
            client
                .delete_inbox_grant_user(FusionAuthUserId::try_new("active").unwrap())
                .await
        ),
        Some(ErrorCode::Conflict)
    );
    assert_eq!(
        code(
            client
                .completed_microsoft_grant(Uuid::now_v7(), Uuid::now_v7())
                .await
        ),
        Some(ErrorCode::Forbidden)
    );
}

#[tokio::test]
async fn a_malformed_request_is_refused_as_invalid_without_reaching_the_service() {
    let auth = Arc::new(FakeAuth::default());
    let (_, channel) = connect(Arc::clone(&auth), Some(EMAIL)).await;
    let mut raw = crate::generated::account_links_client::AccountLinksClient::new(channel);

    let status = raw
        .delete_inbox_grant_user(crate::generated::DeleteInboxGrantUserRequest {
            fusionauth_user_id: String::new(),
        })
        .await
        .unwrap_err();

    assert_eq!(
        RpcError::<crate::AuthErrors>::from_status(&status, false).code(),
        Some(ErrorCode::InvalidRequest)
    );
    assert!(auth.calls().is_empty());
}

#[tokio::test]
async fn a_caller_the_policy_does_not_list_is_refused_without_reaching_the_service() {
    let auth = Arc::new(FakeAuth::default());
    let (harness, _) = connect(Arc::clone(&auth), Some(HARNESS)).await;
    let (unknown, _) = connect(
        Arc::clone(&auth),
        Some("spiffe://macro.com/local/search-service"),
    )
    .await;
    let (anonymous, _) = connect(Arc::clone(&auth), None).await;

    for refused in [
        harness
            .delete_inbox_grant_user(FusionAuthUserId::try_new("stub").unwrap())
            .await
            .unwrap_err(),
        unknown.settle(user(LINKED_USER)).await.unwrap_err(),
        anonymous.settle(user(LINKED_USER)).await.unwrap_err(),
    ] {
        // No domain code: callers must not read it as a refused grant.
        assert_eq!(refused.code(), None);
        assert_eq!(refused.grpc_code(), tonic::Code::PermissionDenied);
    }
    assert!(auth.calls().is_empty());
}

impl TeamAgentOperations for FakeAuth {
    type Error = ErrorResponse;

    async fn finish_agent_removal(
        &self,
        team_id: Uuid,
        agent: MacroUserIdStr<'static>,
    ) -> Result<(), ErrorResponse> {
        self.record(format!("finish {team_id} {agent}"));
        if team_id.is_nil() {
            return Err(ErrorResponse::new(ErrorCode::ComputerBusy, "computer busy"));
        }
        if team_id == Uuid::from_u128(3) {
            return Err(ErrorResponse::new(ErrorCode::NotFound, "agent gone"));
        }
        Ok(())
    }

    async fn issue_agent_enrollment(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> Result<Option<AgentEnrollment>, ErrorResponse> {
        self.record(format!("issue {computer} {generation}"));
        Ok(Some(AgentEnrollment::new(
            user(LINKED_USER),
            [("AGENT_KEY".to_owned(), "test-value".to_owned())].into(),
        )))
    }

    async fn redeliver_agent_enrollment(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> Result<Option<AgentEnrollment>, ErrorResponse> {
        self.record(format!("redeliver {computer} {generation}"));
        if computer.as_uuid().is_nil() {
            return Err(ErrorResponse::new(ErrorCode::NotFound, "computer gone"));
        }
        Ok(None)
    }
}

#[tokio::test]
async fn the_harness_can_finish_removal_and_enroll_agents_over_the_wire() {
    let auth = Arc::new(FakeAuth::default());
    let (harness, _) = connect(Arc::clone(&auth), Some(HARNESS)).await;
    let team = Uuid::from_u128(1);
    let computer = ComputerId::new_from_uuid(Uuid::from_u128(2));
    let generation = EnrollmentGeneration::new(u32::MAX);

    harness
        .finish_agent_removal(team, user(LINKED_USER))
        .await
        .unwrap();
    let issued = harness
        .issue_agent_enrollment(computer, generation)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(issued.agent_user_id, user(LINKED_USER));
    assert_eq!(issued.environment()["AGENT_KEY"], "test-value");
    assert_eq!(
        harness
            .redeliver_agent_enrollment(computer, generation)
            .await
            .unwrap(),
        None
    );

    assert_eq!(
        code(
            harness
                .finish_agent_removal(Uuid::nil(), user(LINKED_USER))
                .await
        ),
        Some(ErrorCode::ComputerBusy)
    );
    let missing_team = Uuid::from_u128(3);
    assert_eq!(
        code(
            harness
                .finish_agent_removal(missing_team, user(LINKED_USER))
                .await
        ),
        Some(ErrorCode::NotFound)
    );
    let missing = ComputerId::new_from_uuid(Uuid::nil());
    assert_eq!(
        code(
            harness
                .redeliver_agent_enrollment(missing, generation)
                .await
        ),
        Some(ErrorCode::NotFound)
    );
    assert_eq!(
        auth.calls(),
        [
            format!("finish {team} {LINKED_USER}"),
            format!("issue {computer} {generation}"),
            format!("redeliver {computer} {generation}"),
            format!("finish {} {LINKED_USER}", Uuid::nil()),
            format!("finish {missing_team} {LINKED_USER}"),
            format!("redeliver {missing} {generation}"),
        ]
    );
}

#[tokio::test]
async fn team_agent_operations_refuse_other_callers_before_reaching_the_service() {
    let auth = Arc::new(FakeAuth::default());
    let computer = ComputerId::new_from_uuid(Uuid::from_u128(2));
    let generation = EnrollmentGeneration::new(3);

    for identity in [
        Some(EMAIL),
        Some("spiffe://macro.com/local/calendar-service"),
        Some("spiffe://macro.com/local/document-storage-service"),
        None,
    ] {
        let (caller, _) = connect(Arc::clone(&auth), identity).await;
        for refused in [
            caller
                .finish_agent_removal(Uuid::from_u128(1), user(LINKED_USER))
                .await
                .unwrap_err(),
            caller
                .issue_agent_enrollment(computer, generation)
                .await
                .unwrap_err(),
            caller
                .redeliver_agent_enrollment(computer, generation)
                .await
                .unwrap_err(),
        ] {
            assert_eq!(refused.grpc_code(), tonic::Code::PermissionDenied);
            assert_eq!(refused.code(), None);
        }
    }
    assert!(auth.calls().is_empty());
}

#[tokio::test]
async fn malformed_team_agent_requests_do_not_reach_the_service() {
    use crate::generated::{
        AgentEnrollmentRequest, FinishAgentRemovalRequest,
        team_agent_operations_client::TeamAgentOperationsClient,
    };

    let auth = Arc::new(FakeAuth::default());
    let (_, channel) = connect(Arc::clone(&auth), Some(HARNESS)).await;
    let mut raw = TeamAgentOperationsClient::new(channel);

    for refused in [
        raw.finish_agent_removal(FinishAgentRemovalRequest {
            team_id: Uuid::from_u128(1).to_string(),
            agent_user_id: "invalid".to_owned(),
        })
        .await
        .unwrap_err(),
        raw.issue_agent_enrollment(AgentEnrollmentRequest {
            computer_id: "invalid".to_owned(),
            generation: Some(3),
        })
        .await
        .unwrap_err(),
        raw.redeliver_agent_enrollment(AgentEnrollmentRequest {
            computer_id: Uuid::from_u128(2).to_string(),
            generation: None,
        })
        .await
        .unwrap_err(),
    ] {
        assert_eq!(refused.code(), tonic::Code::InvalidArgument);
        assert_eq!(
            RpcError::<crate::AuthErrors>::from_status(&refused, false).code(),
            Some(ErrorCode::InvalidRequest)
        );
    }
    assert!(auth.calls().is_empty());
}
