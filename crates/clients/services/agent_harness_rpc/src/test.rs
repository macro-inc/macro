//! The SDK client against the real server stack (`macro_rpc`'s server) over
//! an in-memory connection, backed by a fake harness: every call answers
//! over the wire what the fake answers directly, errors keep their code, a
//! request the client never sends is refused, and a caller the policy does
//! not list never reaches the fake.

use std::convert::Infallible;
use std::future::{Ready, ready};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use hyper_util::rt::TokioIo;
use macro_rpc::error::RpcError;
use macro_rpc::server::{PeerIdentity, ServerBuilder, ServerSettings};
use pretty_assertions::assert_eq;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tonic::body::Body;
use tonic::codegen::http;
use tonic::server::NamedService;
use uuid::Uuid;

use crate::api::{
    AgentRepo, MacroUserIdStr, Owner, PersonaSeed, ProfileChange, ProfileCommit, PurgeOutcome,
    RepoToken,
};
use crate::client::HarnessRpcClient;
use crate::errors::{ErrorCode, ErrorResponse};
use crate::service::{AgentRepos, OwnedEntities};

const AGENT: &str = "macro|agent@example.com";
const STRANGER: &str = "macro|stranger@example.com";
const TEAM: &str = "0195f1a2-0000-7000-8000-000000000001";
const OTHER_TEAM: &str = "0195f1a2-0000-7000-8000-000000000002";
const AUTH: &str = "spiffe://macro.com/local/authentication-service";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(id.to_owned()).unwrap()
}

fn repo(team: &str) -> AgentRepo {
    AgentRepo {
        agent_user_id: user(AGENT),
        team_id: team.parse().unwrap(),
    }
}

fn seed() -> PersonaSeed {
    PersonaSeed {
        creator_id: Some(user("macro|admin@example.com")),
        name: "Ada".to_owned(),
        job_description: "Triage the inbox".to_owned(),
        personality: "Brief".to_owned(),
        voice: None,
    }
}

/// What the fake was asked, in order, and what it answers.
#[derive(Default)]
struct FakeHarness {
    calls: Mutex<Vec<String>>,
    seeds: Mutex<Vec<(AgentRepo, PersonaSeed)>>,
}

impl FakeHarness {
    fn record(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    /// The fake's one team: any other is a mismatch.
    fn check_team(repo: &AgentRepo) -> Result<(), ErrorResponse> {
        if repo.team_id.to_string() == TEAM {
            return Ok(());
        }
        Err(ErrorResponse::new(
            ErrorCode::TeamMismatch,
            "the agent's repo belongs to another team",
        ))
    }
}

impl AgentRepos for FakeHarness {
    type Error = ErrorResponse;

    async fn create_repo(
        &self,
        repo: AgentRepo,
        seed: PersonaSeed,
    ) -> Result<RepoToken, ErrorResponse> {
        self.record(format!("create {} {}", repo.agent_user_id, repo.team_id));
        self.seeds.lock().unwrap().push((repo.clone(), seed));
        Self::check_team(&repo)?;
        Ok(RepoToken::new("mrt_minted").unwrap())
    }

    async fn ensure_repo(
        &self,
        repo: AgentRepo,
        _seed: PersonaSeed,
        token: RepoToken,
    ) -> Result<(), ErrorResponse> {
        self.record(format!("ensure {} {}", repo.agent_user_id, token.expose()));
        if token.expose() != "mrt_original" {
            return Err(ErrorResponse::new(
                ErrorCode::InvalidToken,
                "token mismatch",
            ));
        }
        Ok(())
    }

    async fn delete_repo(
        &self,
        agent_user_id: MacroUserIdStr<'static>,
    ) -> Result<(), ErrorResponse> {
        self.record(format!("delete {agent_user_id}"));
        Ok(())
    }

    async fn voice(&self, repo: AgentRepo) -> Result<Option<String>, ErrorResponse> {
        self.record(format!("voice {}", repo.agent_user_id));
        Self::check_team(&repo)?;
        Ok(match repo.agent_user_id.as_ref() {
            AGENT => Some("aura-2-thalia-en".to_owned()),
            _ => None,
        })
    }

    async fn set_voice(&self, repo: AgentRepo, model: String) -> Result<(), ErrorResponse> {
        self.record(format!("set_voice {} {model}", repo.agent_user_id));
        Ok(())
    }

    async fn set_profile(
        &self,
        repo: AgentRepo,
        change: ProfileChange,
    ) -> Result<ProfileCommit, ErrorResponse> {
        self.record(format!(
            "set_profile {} {:?} {:?}",
            repo.agent_user_id, change.name, change.job_description
        ));
        Ok(match repo.agent_user_id.as_ref() {
            AGENT => ProfileCommit::Committed,
            _ => ProfileCommit::NoRepo,
        })
    }
}

impl OwnedEntities for FakeHarness {
    type Error = ErrorResponse;

    async fn purge_owned_agent_session(
        &self,
        id: Uuid,
        owner: Owner,
    ) -> Result<PurgeOutcome, ErrorResponse> {
        self.record(format!("purge_session {id} {owner}"));
        Ok(match owner {
            Owner::Team(_) => PurgeOutcome::Purged,
            Owner::User(_) | Owner::Bot(_) => PurgeOutcome::OwnedElsewhere,
        })
    }

    async fn purge_owned_scheduled_action(
        &self,
        id: Uuid,
        owner: Owner,
    ) -> Result<PurgeOutcome, ErrorResponse> {
        self.record(format!("purge_action {id} {owner}"));
        Ok(PurgeOutcome::Purged)
    }

    async fn delete_user_agent_sessions(
        &self,
        user: MacroUserIdStr<'static>,
    ) -> Result<(), ErrorResponse> {
        self.record(format!("delete_sessions {user}"));
        Ok(())
    }

    async fn delete_user_scheduled_actions(
        &self,
        user: MacroUserIdStr<'static>,
    ) -> Result<(), ErrorResponse> {
        self.record(format!("delete_actions {user}"));
        Err(ErrorResponse::new(ErrorCode::Internal, "database down"))
    }

    async fn remove_agent_connections(
        &self,
        agent: MacroUserIdStr<'static>,
    ) -> Result<(), ErrorResponse> {
        self.record(format!("remove_connections {agent}"));
        match agent.as_ref() {
            AGENT => Ok(()),
            _ => Err(ErrorResponse::new(ErrorCode::NotAnAgent, "not an agent")),
        }
    }
}

/// A client of `harness` over an in-memory connection whose certificate
/// named `identity` (none: a connection that established no caller), and
/// the raw channel for calls the SDK never makes.
async fn connect(
    harness: Arc<FakeHarness>,
    identity: Option<&str>,
) -> (HarnessRpcClient, tonic::transport::Channel) {
    let server = crate::server::add_services(
        ServerBuilder::new(ServerSettings::default()),
        Arc::clone(&harness),
        harness,
    );
    let channel = connect_to(server, identity).await;
    (HarnessRpcClient::over_channel(channel.clone()), channel)
}

async fn connect_to(server: ServerBuilder, identity: Option<&str>) -> tonic::transport::Channel {
    let server = server.build().await.unwrap();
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
    tonic::transport::Endpoint::from_static("http://in-process")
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

/// Count calls that get a bare UNAVAILABLE, as when delivery is ambiguous.
#[derive(Clone)]
struct UnavailableRepos(Arc<AtomicUsize>);

impl NamedService for UnavailableRepos {
    const NAME: &'static str = "agent_harness.v1.AgentRepos";
}

impl tower::Service<http::Request<Body>> for UnavailableRepos {
    type Response = http::Response<Body>;
    type Error = Infallible;
    type Future = Ready<Result<Self::Response, Self::Error>>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _: http::Request<Body>) -> Self::Future {
        self.0.fetch_add(1, Ordering::Relaxed);
        ready(Ok(tonic::Status::unavailable("answer lost").into_http()))
    }
}

#[tokio::test]
async fn create_repo_does_not_retry_after_an_unavailable_response() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let server = ServerBuilder::new(ServerSettings::default())
        .add_service(UnavailableRepos(Arc::clone(&attempts)));
    let client = HarnessRpcClient::over_channel(connect_to(server, Some(AUTH)).await);

    let error = client.create_repo(repo(TEAM), seed()).await.unwrap_err();

    assert_eq!(error.grpc_code(), tonic::Code::Unavailable);
    assert_eq!(error.code(), None);
    assert_eq!(attempts.load(Ordering::Relaxed), 1);
}

fn code<Value: std::fmt::Debug>(
    result: Result<Value, crate::HarnessRpcError>,
) -> Option<ErrorCode> {
    result.unwrap_err().code()
}

#[tokio::test]
async fn every_repo_call_answers_over_the_wire_what_the_service_answers() {
    let harness = Arc::new(FakeHarness::default());
    let (client, _) = connect(Arc::clone(&harness), Some(AUTH)).await;
    let stranger = AgentRepo {
        agent_user_id: user(STRANGER),
        team_id: TEAM.parse().unwrap(),
    };

    let token = client.create_repo(repo(TEAM), seed()).await.unwrap();
    assert_eq!(token.expose(), "mrt_minted");
    client
        .ensure_repo(repo(TEAM), seed(), RepoToken::new("mrt_original").unwrap())
        .await
        .unwrap();
    client.delete_repo(user(AGENT)).await.unwrap();
    assert_eq!(
        client.voice(repo(TEAM)).await.unwrap().as_deref(),
        Some("aura-2-thalia-en")
    );
    assert_eq!(client.voice(stranger.clone()).await.unwrap(), None);
    client
        .set_voice(repo(TEAM), "aura-2-orion-en".to_owned())
        .await
        .unwrap();
    let rename = ProfileChange {
        name: Some("Grace".to_owned()),
        job_description: None,
    };
    assert_eq!(
        client
            .set_profile(repo(TEAM), rename.clone())
            .await
            .unwrap(),
        ProfileCommit::Committed
    );
    assert_eq!(
        client.set_profile(stranger, rename).await.unwrap(),
        ProfileCommit::NoRepo
    );

    assert_eq!(
        harness.calls(),
        vec![
            format!("create {AGENT} {TEAM}"),
            format!("ensure {AGENT} mrt_original"),
            format!("delete {AGENT}"),
            format!("voice {AGENT}"),
            format!("voice {STRANGER}"),
            format!("set_voice {AGENT} aura-2-orion-en"),
            format!("set_profile {AGENT} Some(\"Grace\") None"),
            format!("set_profile {STRANGER} Some(\"Grace\") None"),
        ]
    );
    assert_eq!(
        harness.seeds.lock().unwrap().clone(),
        vec![(repo(TEAM), seed())]
    );
}

#[tokio::test]
async fn every_owned_entity_call_answers_over_the_wire_what_the_service_answers() {
    let harness = Arc::new(FakeHarness::default());
    let (client, _) = connect(Arc::clone(&harness), Some(AUTH)).await;
    let id = Uuid::now_v7();
    let team = Owner::Team(TEAM.parse().unwrap());

    assert_eq!(
        client
            .purge_owned_agent_session(id, team.clone())
            .await
            .unwrap(),
        PurgeOutcome::Purged
    );
    assert_eq!(
        client
            .purge_owned_agent_session(id, Owner::User(user(AGENT)))
            .await
            .unwrap(),
        PurgeOutcome::OwnedElsewhere
    );
    assert_eq!(
        client.purge_owned_scheduled_action(id, team).await.unwrap(),
        PurgeOutcome::Purged
    );
    client
        .delete_user_agent_sessions(user(AGENT))
        .await
        .unwrap();
    client.remove_agent_connections(user(AGENT)).await.unwrap();

    assert_eq!(
        harness.calls(),
        vec![
            format!("purge_session {id} {TEAM}"),
            format!("purge_session {id} {AGENT}"),
            format!("purge_action {id} {TEAM}"),
            format!("delete_sessions {AGENT}"),
            format!("remove_connections {AGENT}"),
        ]
    );
}

#[tokio::test]
async fn a_service_error_reaches_the_caller_with_its_code() {
    let harness = Arc::new(FakeHarness::default());
    let (client, _) = connect(Arc::clone(&harness), Some(AUTH)).await;

    assert_eq!(
        code(client.create_repo(repo(OTHER_TEAM), seed()).await),
        Some(ErrorCode::TeamMismatch)
    );
    assert_eq!(
        code(
            client
                .ensure_repo(repo(TEAM), seed(), RepoToken::new("mrt_other").unwrap())
                .await
        ),
        Some(ErrorCode::InvalidToken)
    );
    assert_eq!(
        code(client.remove_agent_connections(user(STRANGER)).await),
        Some(ErrorCode::NotAnAgent)
    );
    assert_eq!(
        code(client.delete_user_scheduled_actions(user(AGENT)).await),
        Some(ErrorCode::Internal)
    );
}

#[tokio::test]
async fn a_malformed_request_is_refused_as_invalid_without_reaching_the_service() {
    use crate::generated as proto;
    let harness = Arc::new(FakeHarness::default());
    let (_, channel) = connect(Arc::clone(&harness), Some(AUTH)).await;
    let mut repos = proto::agent_repos_client::AgentReposClient::new(channel.clone());
    let mut owned = proto::owned_entities_client::OwnedEntitiesClient::new(channel);

    let statuses = [
        repos
            .create_repo(proto::CreateRepoRequest {
                agent_user_id: AGENT.to_owned(),
                team_id: TEAM.to_owned(),
                seed: None,
            })
            .await
            .unwrap_err(),
        repos
            .set_profile(proto::SetProfileRequest {
                agent_user_id: AGENT.to_owned(),
                team_id: TEAM.to_owned(),
                name: None,
                job_description: None,
            })
            .await
            .unwrap_err(),
        owned
            .purge_owned_agent_session(proto::PurgeOwnedRequest {
                id: Uuid::now_v7().to_string(),
                owner: None,
            })
            .await
            .unwrap_err(),
        owned
            .delete_user_agent_sessions(proto::DeleteUserEntitiesRequest {
                user_id: String::new(),
            })
            .await
            .unwrap_err(),
    ];
    for status in statuses {
        assert_eq!(
            RpcError::<crate::HarnessErrors>::from_status(&status, false).code(),
            Some(ErrorCode::InvalidRequest)
        );
    }
    // As the HTTP route answered 404, an id that names no user names no repo.
    let unknown = repos
        .delete_repo(proto::DeleteRepoRequest {
            agent_user_id: "agent@example.com".to_owned(),
        })
        .await
        .unwrap_err();
    assert_eq!(
        RpcError::<crate::HarnessErrors>::from_status(&unknown, false).code(),
        Some(ErrorCode::NotFound)
    );
    assert!(harness.calls().is_empty());
}

#[tokio::test]
async fn a_caller_the_policy_does_not_list_is_refused_without_reaching_the_service() {
    let harness = Arc::new(FakeHarness::default());
    let (email, _) = connect(
        Arc::clone(&harness),
        Some("spiffe://macro.com/local/email-service"),
    )
    .await;
    let (outside, _) = connect(
        Arc::clone(&harness),
        Some("spiffe://example.com/local/authentication-service"),
    )
    .await;
    let (anonymous, _) = connect(Arc::clone(&harness), None).await;

    for refused in [
        email.create_repo(repo(TEAM), seed()).await.unwrap_err(),
        email
            .ensure_repo(repo(TEAM), seed(), RepoToken::new("mrt_original").unwrap())
            .await
            .unwrap_err(),
        email.delete_repo(user(AGENT)).await.unwrap_err(),
        email.voice(repo(TEAM)).await.unwrap_err(),
        email
            .set_voice(repo(TEAM), "aura-2-thalia-en".to_owned())
            .await
            .unwrap_err(),
        email
            .set_profile(
                repo(TEAM),
                ProfileChange {
                    name: Some("Ada".to_owned()),
                    job_description: None,
                },
            )
            .await
            .unwrap_err(),
        email
            .purge_owned_agent_session(Uuid::now_v7(), Owner::Team(TEAM.parse().unwrap()))
            .await
            .unwrap_err(),
        email
            .purge_owned_scheduled_action(Uuid::now_v7(), Owner::Team(TEAM.parse().unwrap()))
            .await
            .unwrap_err(),
        outside
            .delete_user_agent_sessions(user(AGENT))
            .await
            .unwrap_err(),
        email
            .delete_user_scheduled_actions(user(AGENT))
            .await
            .unwrap_err(),
        anonymous
            .remove_agent_connections(user(AGENT))
            .await
            .unwrap_err(),
    ] {
        // No domain code: a deployment fault, not the user's.
        assert_eq!(refused.code(), None);
        assert_eq!(refused.grpc_code(), tonic::Code::PermissionDenied);
    }
    assert!(harness.calls().is_empty());
}

/// Any persona seed the API can carry.
fn any_seed() -> impl proptest::strategy::Strategy<Value = PersonaSeed> {
    use proptest::prelude::*;

    (
        proptest::option::of(proptest::collection::vec(b'a'..=b'z', 1..12)),
        any::<String>(),
        any::<String>(),
        any::<String>(),
        proptest::option::of(any::<String>()),
    )
        .prop_map(
            |(creator, name, job_description, personality, voice)| PersonaSeed {
                creator_id: creator.map(|letters| {
                    user(&format!(
                        "macro|{}@example.com",
                        String::from_utf8(letters).unwrap()
                    ))
                }),
                name,
                job_description,
                personality,
                voice,
            },
        )
}

/// `CreateRepo` through the real client and server adapter over an
/// in-process connection: whatever seed is sent reaches the harness intact.
#[test]
fn create_repo_carries_any_seed_intact() {
    use proptest::prelude::*;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let harness = Arc::new(FakeHarness::default());
    let (client, _channel) = runtime.block_on(connect(Arc::clone(&harness), Some(AUTH)));

    proptest!(ProptestConfig::with_cases(128), |(seed in any_seed())| {
        harness.seeds.lock().unwrap().clear();

        let token = runtime.block_on(client.create_repo(repo(TEAM), seed.clone())).unwrap();

        prop_assert_eq!(token.expose(), "mrt_minted");
        prop_assert_eq!(harness.seeds.lock().unwrap().clone(), vec![(repo(TEAM), seed)]);
    });
}
