use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use agent_fold_core::service::FoldedMessageService;
use agent_harness_core::error::{HarnessError, Result as HarnessResult};
use agent_harness_core::model::{CommandOutcome as DomainOutcome, HarnessCommand};
use agent_harness_core::service::ForwardedCommands;
use agent_harness_rpc::{
    CommandEnvelope, CommandForwarding as _, CommandKind, CommandOutcome, ErrorCode,
    ForwardCommandRequest, ForwardTarget,
};
use agent_session_core::model::{AgentSessionId, ClaimOutcome, ReplicaId};
use agent_session_core::ports::{
    NoOpAgentSessionNameGenerator, NoOpRealtime, NoOpTurnObserver, NoopLifecyclePublisher,
    SessionOwnership as _,
};
use agent_session_core::service::AgentSessionServiceImpl;
use agent_session_core::testing::{InMemoryAgentSessionRepo, test_agent_session};
use harness_id::HarnessId;
use tokio_util::sync::CancellationToken;

use super::CommandForwardingServer;

struct StubHarness {
    calls: AtomicUsize,
    outcome: DomainOutcome,
}

impl StubHarness {
    fn returning(outcome: DomainOutcome) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            outcome,
        }
    }
}

impl ForwardedCommands for StubHarness {
    async fn execute_forwarded(
        &self,
        _session_id: AgentSessionId,
        _command: HarnessCommand,
    ) -> HarnessResult<DomainOutcome> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.outcome)
    }
}

struct FailingHarness;

impl ForwardedCommands for FailingHarness {
    async fn execute_forwarded(
        &self,
        session_id: AgentSessionId,
        _command: HarnessCommand,
    ) -> HarnessResult<DomainOutcome> {
        Err(HarnessError::Disconnected(session_id))
    }
}

fn sessions_for(
    repo: InMemoryAgentSessionRepo,
    replica: ReplicaId,
) -> AgentSessionServiceImpl<
    InMemoryAgentSessionRepo,
    FoldedMessageService<InMemoryAgentSessionRepo>,
    NoOpRealtime,
    NoOpAgentSessionNameGenerator,
> {
    AgentSessionServiceImpl::new(
        repo.clone(),
        FoldedMessageService::new(repo),
        NoOpRealtime,
        NoOpAgentSessionNameGenerator,
        Arc::new(NoOpTurnObserver),
        Arc::new(NoopLifecyclePublisher),
        replica,
    )
}

fn delete_request(session_id: AgentSessionId, target: ForwardTarget) -> ForwardCommandRequest {
    ForwardCommandRequest {
        request_id: macro_uuid::Uuid::new_v4(),
        session_id,
        target,
        command: CommandEnvelope {
            kind: CommandKind::Delete,
            payload_json: Vec::new(),
        },
    }
}

#[tokio::test]
async fn replica_target_verifies_ownership_and_executes_when_ours() {
    let repo = InMemoryAgentSessionRepo::new();
    let session = test_agent_session(AgentSessionId::new());
    let session_id = session.id;
    repo.insert_session(session);
    let own_replica = ReplicaId::mint();
    let peer_replica = ReplicaId::mint();
    repo.heartbeat(own_replica, None).await.unwrap();
    repo.heartbeat(peer_replica, None).await.unwrap();

    let harness = Arc::new(StubHarness::returning(DomainOutcome::Queued));
    let server = CommandForwardingServer::new(
        own_replica,
        sessions_for(repo.clone(), own_replica),
        Arc::new(|_| false),
        Arc::clone(&harness),
        CancellationToken::new(),
    );

    // Wrong target replica ID -> NotOwner.
    let err = server
        .forward_command(delete_request(
            session_id,
            ForwardTarget::Replica(peer_replica),
        ))
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotOwner);
    assert_eq!(harness.calls.load(Ordering::SeqCst), 0);

    // Unmanaged session -> NotOwner (caller will re-read and take locally).
    let err = server
        .forward_command(delete_request(
            session_id,
            ForwardTarget::Replica(own_replica),
        ))
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotOwner);
    assert_eq!(harness.calls.load(Ordering::SeqCst), 0);

    // Claimed by peer -> NotOwner (never re-forwards).
    assert!(matches!(
        repo.claim(session_id, peer_replica).await.unwrap(),
        ClaimOutcome::Claimed(_)
    ));
    let err = server
        .forward_command(delete_request(
            session_id,
            ForwardTarget::Replica(own_replica),
        ))
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotOwner);

    // Peer drains and we claim -> executes and returns real Queued outcome!
    repo.begin_draining(peer_replica).await.unwrap();
    assert!(matches!(
        repo.claim(session_id, own_replica).await.unwrap(),
        ClaimOutcome::Claimed(_)
    ));
    let outcome = server
        .forward_command(delete_request(
            session_id,
            ForwardTarget::Replica(own_replica),
        ))
        .await
        .unwrap();
    assert_eq!(outcome, CommandOutcome::Queued);
    assert_eq!(harness.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn harness_target_verifies_socket_connected_and_propagates_errors() {
    let repo = InMemoryAgentSessionRepo::new();
    let own_replica = ReplicaId::mint();
    let connected_harness = HarnessId::new_from_uuid(macro_uuid::Uuid::new_v4());
    let disconnected_harness = HarnessId::new_from_uuid(macro_uuid::Uuid::new_v4());

    let server = CommandForwardingServer::new(
        own_replica,
        sessions_for(repo, own_replica),
        Arc::new(move |id| id == connected_harness),
        Arc::new(FailingHarness),
        CancellationToken::new(),
    );

    // Harness not held here -> NotOwner so caller re-resolves.
    let err = server
        .forward_command(delete_request(
            AgentSessionId::TEST_A,
            ForwardTarget::Harness(disconnected_harness),
        ))
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotOwner);

    // Harness held here -> executes and propagates real Disconnected error.
    let err = server
        .forward_command(delete_request(
            AgentSessionId::TEST_A,
            ForwardTarget::Harness(connected_harness),
        ))
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Disconnected);
}

#[tokio::test]
async fn draining_server_rejects_new_forwarded_commands() {
    let repo = InMemoryAgentSessionRepo::new();
    let own_replica = ReplicaId::mint();
    let draining = CancellationToken::new();
    draining.cancel();
    let harness = Arc::new(StubHarness::returning(DomainOutcome::Completed));
    let server = CommandForwardingServer::new(
        own_replica,
        sessions_for(repo, own_replica),
        Arc::new(|_| true),
        Arc::clone(&harness),
        draining,
    );

    let err = server
        .forward_command(delete_request(
            AgentSessionId::TEST_A,
            ForwardTarget::Replica(own_replica),
        ))
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Draining);
    assert_eq!(harness.calls.load(Ordering::SeqCst), 0);
}

struct HandshakeFailingHarness;

impl ForwardedCommands for HandshakeFailingHarness {
    async fn execute_forwarded(
        &self,
        _session_id: AgentSessionId,
        _command: HarnessCommand,
    ) -> HarnessResult<DomainOutcome> {
        Err(HarnessError::Handshake(
            "the runtime did not load the adopted session".to_owned(),
        ))
    }
}

#[tokio::test]
async fn attach_adopted_executes_synchronously_and_propagates_handshake_errors() {
    let repo = InMemoryAgentSessionRepo::new();
    let own_replica = ReplicaId::mint();
    let harness_id = HarnessId::new_from_uuid(macro_uuid::Uuid::new_v4());

    let request = || ForwardCommandRequest {
        request_id: macro_uuid::Uuid::new_v4(),
        session_id: AgentSessionId::TEST_A,
        target: ForwardTarget::Harness(harness_id),
        command: CommandEnvelope {
            kind: CommandKind::AttachAdopted,
            payload_json: Vec::new(),
        },
    };

    let ok_harness = Arc::new(StubHarness::returning(DomainOutcome::Completed));
    let ok_server = CommandForwardingServer::new(
        own_replica,
        sessions_for(repo.clone(), own_replica),
        Arc::new(move |id| id == harness_id),
        Arc::clone(&ok_harness),
        CancellationToken::new(),
    );
    let outcome = ok_server.forward_command(request()).await.unwrap();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(ok_harness.calls.load(Ordering::SeqCst), 1);

    let err_server = CommandForwardingServer::new(
        own_replica,
        sessions_for(repo, own_replica),
        Arc::new(move |id| id == harness_id),
        Arc::new(HandshakeFailingHarness),
        CancellationToken::new(),
    );
    let err = err_server.forward_command(request()).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::Handshake);
    assert_eq!(err.message, "the runtime did not load the adopted session");
}
