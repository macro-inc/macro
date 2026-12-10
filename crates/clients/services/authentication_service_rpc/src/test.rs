use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{TimeZone, Utc};
use hyper_util::rt::TokioIo;
use macro_rpc::error::RpcError;
use macro_rpc::server::{PeerIdentity, RpcServer, ServerBuilder, ServerSettings};
use macro_user_id::cowlike::CowLike;
use pretty_assertions::assert_eq;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tonic::Code;
use tonic::transport::{Channel, Endpoint};
use uuid::Uuid;

use crate::api::{
    AgentEnrollment, CompletedMicrosoftGrant, ComputerId, EnrollmentGeneration, FusionAuthUserId,
    GithubAccessToken, GithubLink, GoogleAccessToken, IdentityProviderName, InboxGrantRelocation,
    LinkedEmail, MacroUserIdStr, MicrosoftAccessToken, MicrosoftGrantBinding,
    ReleasedMicrosoftGrant, StripeCustomerId, SubscriptionPeriod, SubscriptionScope,
};
use crate::caller::{CallerService, Rpc, allows};
use crate::client::AuthRpcClient;
use crate::errors::{AuthRpcError, ErrorCode, ErrorResponse};
use crate::server::add_services;
use crate::service::{AccountLinks, AiBilling, ProviderTokens, TeamAgentOperations};

#[derive(Default)]
struct FakeAuth {
    invoked: AtomicBool,
    fail_with: Option<ErrorResponse>,
}

impl FakeAuth {
    fn mark_invoked(&self) -> Result<(), ErrorResponse> {
        self.invoked.store(true, Ordering::SeqCst);
        if let Some(error) = &self.fail_with {
            return Err(error.clone());
        }
        Ok(())
    }

    fn was_invoked(&self) -> bool {
        self.invoked.load(Ordering::SeqCst)
    }
}

impl ProviderTokens for FakeAuth {
    type Error = ErrorResponse;

    async fn google_access_token(
        &self,
        _fusionauth_user_id: FusionAuthUserId,
        _email: LinkedEmail,
    ) -> Result<GoogleAccessToken, ErrorResponse> {
        self.mark_invoked()?;
        Ok(GoogleAccessToken {
            access_token: "ya29.fake".to_owned(),
        })
    }

    async fn microsoft_access_token(
        &self,
        _binding: MicrosoftGrantBinding,
        _force_refresh: bool,
    ) -> Result<MicrosoftAccessToken, ErrorResponse> {
        self.mark_invoked()?;
        Ok(MicrosoftAccessToken {
            access_token: "ms.access".to_owned(),
            scopes: vec!["Mail.Read".to_owned()],
            cached: Some(true),
        })
    }

    async fn microsoft_disconnect_token(
        &self,
        _binding: MicrosoftGrantBinding,
    ) -> Result<MicrosoftAccessToken, ErrorResponse> {
        self.mark_invoked()?;
        Ok(MicrosoftAccessToken {
            access_token: "ms.disconnect".to_owned(),
            scopes: vec!["Mail.Read".to_owned()],
            cached: None,
        })
    }

    async fn github_link(
        &self,
        _user: MacroUserIdStr<'static>,
    ) -> Result<GithubLink, ErrorResponse> {
        self.mark_invoked()?;
        Ok(GithubLink::Linked {
            link_id: Uuid::from_u128(11),
            token: GithubAccessToken {
                access_token: "gho_fake".to_owned(),
            },
        })
    }
}

impl AccountLinks for FakeAuth {
    type Error = ErrorResponse;

    async fn remove_link(
        &self,
        _fusionauth_user_id: FusionAuthUserId,
        _linked_email: LinkedEmail,
        _provider: IdentityProviderName,
    ) -> Result<(), ErrorResponse> {
        self.mark_invoked()
    }

    async fn delete_github_link(
        &self,
        _user: MacroUserIdStr<'static>,
        _link_id: Uuid,
    ) -> Result<(), ErrorResponse> {
        self.mark_invoked()
    }

    async fn completed_microsoft_grant(
        &self,
        attempt_id: Uuid,
        owner: Uuid,
    ) -> Result<CompletedMicrosoftGrant, ErrorResponse> {
        self.mark_invoked()?;
        Ok(CompletedMicrosoftGrant {
            calendar_requested: true,
            grant_id: attempt_id,
            generation: 2,
            owner,
            email: "outlook@example.com".to_owned(),
            tenant_id: "tenant".to_owned(),
            mailbox_id: "mailbox".to_owned(),
            scopes: vec!["Mail.Read".to_owned()],
        })
    }

    async fn revoke_microsoft_grant(
        &self,
        _grant: ReleasedMicrosoftGrant,
    ) -> Result<(), ErrorResponse> {
        self.mark_invoked()
    }

    async fn relocate_inbox_grant(
        &self,
        _relocation: InboxGrantRelocation,
    ) -> Result<FusionAuthUserId, ErrorResponse> {
        self.mark_invoked()?;
        Ok(FusionAuthUserId::try_new("fa-shared").unwrap())
    }

    async fn delete_inbox_grant_user(
        &self,
        _fusionauth_user_id: FusionAuthUserId,
    ) -> Result<(), ErrorResponse> {
        self.mark_invoked()
    }
}

impl AiBilling for FakeAuth {
    type Error = ErrorResponse;

    async fn settle(&self, _user: MacroUserIdStr<'static>) -> Result<(), ErrorResponse> {
        self.mark_invoked()
    }

    async fn subscription_period(
        &self,
        _customer: StripeCustomerId,
        _scope: SubscriptionScope,
    ) -> Result<Option<SubscriptionPeriod>, ErrorResponse> {
        self.mark_invoked()?;
        Ok(Some(SubscriptionPeriod {
            start: Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap(),
            end: Utc.with_ymd_and_hms(2026, 2, 1, 0, 0, 0).unwrap(),
        }))
    }
}

impl TeamAgentOperations for FakeAuth {
    type Error = ErrorResponse;

    async fn finish_agent_removal(
        &self,
        _team_id: Uuid,
        _agent: MacroUserIdStr<'static>,
    ) -> Result<(), ErrorResponse> {
        self.mark_invoked()
    }

    async fn issue_agent_enrollment(
        &self,
        _computer: ComputerId,
        _generation: EnrollmentGeneration,
    ) -> Result<Option<AgentEnrollment>, ErrorResponse> {
        self.mark_invoked()?;
        let mut env = BTreeMap::new();
        env.insert("MACRO_API_KEY".to_owned(), "issued-key".to_owned());
        Ok(Some(AgentEnrollment::new(
            MacroUserIdStr::parse_from_str("macro|agent@example.com")
                .unwrap()
                .into_owned(),
            env,
        )))
    }

    async fn redeliver_agent_enrollment(
        &self,
        _computer: ComputerId,
        _generation: EnrollmentGeneration,
    ) -> Result<Option<AgentEnrollment>, ErrorResponse> {
        self.mark_invoked()?;
        Ok(None)
    }
}

async fn start_server(fake: Arc<FakeAuth>) -> RpcServer {
    add_services(
        ServerBuilder::new(ServerSettings::default()),
        fake.clone(),
        fake.clone(),
        fake.clone(),
        fake,
    )
    .build()
    .await
    .unwrap()
}

async fn connect_as(
    server: &RpcServer,
    peer: Option<PeerIdentity>,
    tasks: &TaskTracker,
    shutdown: &CancellationToken,
) -> Channel {
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    tasks.spawn({
        let server = server.clone();
        let tasks = tasks.clone();
        let shutdown = shutdown.clone();
        async move {
            server
                .serve_connection_from(server_io, peer, tasks, shutdown)
                .await;
        }
    });
    let mut client_io = Some(client_io);
    Endpoint::from_static("http://in-process")
        .connect_with_connector(tower::service_fn(move |_| {
            let io = client_io.take();
            async move {
                io.map(TokioIo::new)
                    .ok_or(std::io::Error::other("one connection"))
            }
        }))
        .await
        .unwrap()
}

async fn call_rpc(client: &AuthRpcClient, rpc: Rpc) -> Result<(), AuthRpcError> {
    let user = MacroUserIdStr::parse_from_str("macro|user@example.com")
        .unwrap()
        .into_owned();
    let binding = MicrosoftGrantBinding {
        link_id: Uuid::from_u128(1),
        generation: 2,
        sync_generation: 3,
    };
    match rpc {
        Rpc::ProviderTokensGetGoogleAccessToken => {
            let token = client
                .google_access_token(
                    FusionAuthUserId::try_new("fa-user").unwrap(),
                    LinkedEmail::try_new("user@example.com").unwrap(),
                )
                .await?;
            assert_eq!(token.access_token, "ya29.fake");
        }
        Rpc::ProviderTokensGetMicrosoftAccessToken => {
            let token = client.microsoft_access_token(binding, true).await?;
            assert_eq!(token.access_token, "ms.access");
            assert_eq!(token.cached, Some(true));
        }
        Rpc::ProviderTokensGetMicrosoftDisconnectToken => {
            let token = client.microsoft_disconnect_token(binding).await?;
            assert_eq!(token.access_token, "ms.disconnect");
            assert_eq!(token.cached, None);
        }
        Rpc::ProviderTokensGetGithubLink => {
            let link = client.github_link(user).await?;
            assert!(matches!(
                link,
                GithubLink::Linked { link_id, token }
                    if link_id == Uuid::from_u128(11) && token.access_token == "gho_fake"
            ));
        }
        Rpc::AccountLinksRemoveLink => {
            client
                .remove_link(
                    FusionAuthUserId::try_new("fa-user").unwrap(),
                    LinkedEmail::try_new("user@example.com").unwrap(),
                    IdentityProviderName::try_new("google_gmail").unwrap(),
                )
                .await?;
        }
        Rpc::AccountLinksDeleteGithubLink => {
            client.delete_github_link(user, Uuid::from_u128(11)).await?;
        }
        Rpc::AccountLinksGetCompletedMicrosoftGrant => {
            let grant = client
                .completed_microsoft_grant(Uuid::from_u128(2), Uuid::from_u128(3))
                .await?;
            assert_eq!(grant.grant_id, Uuid::from_u128(2));
            assert_eq!(grant.owner, Uuid::from_u128(3));
        }
        Rpc::AccountLinksRevokeMicrosoftGrant => {
            client
                .revoke_microsoft_grant(ReleasedMicrosoftGrant {
                    grant_id: Uuid::from_u128(4),
                    generation: 1,
                    owner: "owner".to_owned(),
                })
                .await?;
        }
        Rpc::AccountLinksRelocateInboxGrant => {
            let shared = client
                .relocate_inbox_grant(InboxGrantRelocation {
                    email: LinkedEmail::try_new("shared@example.com").unwrap(),
                    owner_fusionauth_user_id: FusionAuthUserId::try_new("fa-owner").unwrap(),
                    desired_user_id: None,
                })
                .await?;
            assert_eq!(shared.as_str(), "fa-shared");
        }
        Rpc::AccountLinksDeleteInboxGrantUser => {
            client
                .delete_inbox_grant_user(FusionAuthUserId::try_new("fa-shared").unwrap())
                .await?;
        }
        Rpc::AiBillingSettle => {
            client.settle(user).await?;
        }
        Rpc::AiBillingGetSubscriptionPeriod => {
            let period = client
                .subscription_period(
                    StripeCustomerId::try_new("cus_123").unwrap(),
                    SubscriptionScope::Personal,
                )
                .await?;
            assert!(period.is_some());
        }
        Rpc::TeamAgentOperationsFinishAgentRemoval => {
            client
                .finish_agent_removal(Uuid::from_u128(5), user)
                .await?;
        }
        Rpc::TeamAgentOperationsIssueAgentEnrollment => {
            let enrollment = client
                .issue_agent_enrollment(
                    ComputerId::new_from_uuid(Uuid::from_u128(6)),
                    EnrollmentGeneration::new(1),
                )
                .await?
                .expect("expected enrollment");
            assert_eq!(
                enrollment
                    .environment()
                    .get("MACRO_API_KEY")
                    .map(String::as_str),
                Some("issued-key")
            );
        }
        Rpc::TeamAgentOperationsRedeliverAgentEnrollment => {
            let enrollment = client
                .redeliver_agent_enrollment(
                    ComputerId::new_from_uuid(Uuid::from_u128(6)),
                    EnrollmentGeneration::new(2),
                )
                .await?;
            assert!(enrollment.is_none());
        }
    }
    Ok(())
}

#[tokio::test]
async fn every_rpc_enforces_spiffe_policy_before_running_handler() {
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();

    for &rpc in Rpc::ALL {
        // Missing identity is rejected with bare PERMISSION_DENIED before handler runs.
        let fake = Arc::new(FakeAuth::default());
        let server = start_server(fake.clone()).await;
        let anon = AuthRpcClient::over_channel(connect_as(&server, None, &tasks, &shutdown).await);
        let err = call_rpc(&anon, rpc).await.unwrap_err();
        assert!(
            matches!(
                err,
                RpcError::Status {
                    code: Code::PermissionDenied,
                    ..
                }
            ),
            "{rpc:?} with no peer expected bare PERMISSION_DENIED, got {err:?}"
        );
        assert!(
            !fake.was_invoked(),
            "{rpc:?} ran handler despite missing peer"
        );

        // Unknown service identity is rejected before handler runs.
        let unknown = AuthRpcClient::over_channel(
            connect_as(
                &server,
                Some(PeerIdentity::new("spiffe://macro.com/prd/unknown-service")),
                &tasks,
                &shutdown,
            )
            .await,
        );
        let err = call_rpc(&unknown, rpc).await.unwrap_err();
        assert!(
            matches!(
                err,
                RpcError::Status {
                    code: Code::PermissionDenied,
                    ..
                }
            ),
            "{rpc:?} with unknown peer expected bare PERMISSION_DENIED, got {err:?}"
        );
        assert!(
            !fake.was_invoked(),
            "{rpc:?} ran handler despite unknown peer"
        );

        // Every CallerService is either allowed (round-trips) or refused before handler runs.
        for &caller in CallerService::ALL {
            let fake = Arc::new(FakeAuth::default());
            let server = start_server(fake.clone()).await;
            let service: &'static str = caller.into();
            let client = AuthRpcClient::over_channel(
                connect_as(
                    &server,
                    Some(PeerIdentity::new(format!(
                        "spiffe://macro.com/prd/{service}"
                    ))),
                    &tasks,
                    &shutdown,
                )
                .await,
            );
            let result = call_rpc(&client, rpc).await;
            if allows(rpc, caller) {
                result.unwrap_or_else(|err| panic!("{service} failed allowed {rpc:?}: {err:?}"));
                assert!(fake.was_invoked(), "{rpc:?} did not invoke handler");
            } else {
                let err = result.expect_err("unauthorized caller must fail");
                assert!(
                    matches!(
                        err,
                        RpcError::Status {
                            code: Code::PermissionDenied,
                            ..
                        }
                    ),
                    "{service} on {rpc:?} expected bare PERMISSION_DENIED, got {err:?}"
                );
                assert!(
                    !fake.was_invoked(),
                    "{service} on {rpc:?} invoked handler despite denial"
                );
            }
        }
    }

    shutdown.cancel();
    tasks.close();
    tasks.wait().await;
}

#[tokio::test]
async fn service_errors_carry_domain_error_codes_over_the_wire() {
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();

    for code in [
        ErrorCode::ReauthorizationRequired,
        ErrorCode::Forbidden,
        ErrorCode::NotFound,
        ErrorCode::Conflict,
        ErrorCode::ComputerBusy,
        ErrorCode::InvalidRequest,
        ErrorCode::Unavailable,
        ErrorCode::Internal,
    ] {
        let fake = Arc::new(FakeAuth {
            invoked: AtomicBool::new(false),
            fail_with: Some(ErrorResponse::new(code, "boom")),
        });
        let server = start_server(fake).await;
        let client = AuthRpcClient::over_channel(
            connect_as(
                &server,
                Some(PeerIdentity::new(
                    "spiffe://macro.com/prd/agent-harness-service",
                )),
                &tasks,
                &shutdown,
            )
            .await,
        );
        let err = client
            .finish_agent_removal(
                Uuid::from_u128(1),
                MacroUserIdStr::parse_from_str("macro|agent@example.com")
                    .unwrap()
                    .into_owned(),
            )
            .await
            .unwrap_err();
        assert_eq!(err.code(), Some(code), "round-trip failed for {code:?}");
    }

    shutdown.cancel();
    tasks.close();
    tasks.wait().await;
}
