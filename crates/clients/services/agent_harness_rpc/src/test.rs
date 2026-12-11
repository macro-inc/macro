use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use agent_session_id::{AgentSessionId, ReplicaId};
use harness_id::HarnessId;
use hyper_util::rt::TokioIo;
use macro_rpc::error::{RpcError, error_code};
use macro_rpc::server::{PeerIdentity, ServerBuilder, ServerSettings, SpiffeEnvironment};
use macro_uuid::Uuid;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tonic::transport::{Channel, Endpoint};

use crate::client::AgentHarnessRpcClient;
use crate::generated as proto;
use crate::{
    AgentHarnessErrors, CommandEnvelope, CommandForwarding, CommandKind, CommandOutcome, ErrorCode,
    ErrorResponse, ForwardCommandRequest, ForwardTarget, peer_identity,
};

const REQUEST_ID: Uuid = Uuid::from_u128(0x0193_0000_0000_7000_8000_0000_0000_0001);
const SESSION_ID: Uuid = Uuid::from_u128(0x0193_0000_0000_7000_8000_0000_0000_0002);
const REPLICA_ID: Uuid = Uuid::from_u128(0x0193_0000_0000_7000_8000_0000_0000_0003);
const HARNESS_ID: Uuid = Uuid::from_u128(0x0193_0000_0000_7000_8000_0000_0000_0004);
const ALLOWED: &str = "spiffe://macro.com/dev/agent-harness-service";

struct FakeForwarding {
    calls: AtomicUsize,
    outcome: Result<CommandOutcome, ErrorCode>,
}

impl FakeForwarding {
    fn returning(outcome: Result<CommandOutcome, ErrorCode>) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            outcome,
        }
    }

    fn call_count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl CommandForwarding for FakeForwarding {
    type Error = ErrorResponse;

    async fn forward_command(
        &self,
        _request: ForwardCommandRequest,
    ) -> Result<CommandOutcome, ErrorResponse> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match self.outcome {
            Ok(outcome) => Ok(outcome),
            Err(code) => Err(ErrorResponse::new(code, "simulated error")),
        }
    }
}

async fn connect(
    identity: Option<&str>,
    outcome: Result<CommandOutcome, ErrorCode>,
) -> (Channel, Arc<FakeForwarding>) {
    let backend = Arc::new(FakeForwarding::returning(outcome));
    let server = crate::server::add_service(
        ServerBuilder::new(ServerSettings::default()),
        backend.clone(),
    )
    .build()
    .await
    .unwrap();
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    let peer = identity.map(|id| PeerIdentity::new(id.to_owned()));
    tokio::spawn(async move {
        server
            .serve_connection_from(
                server_io,
                peer,
                TaskTracker::new(),
                CancellationToken::new(),
            )
            .await;
    });

    let mut client_io = Some(client_io);
    let channel = Endpoint::from_static("http://in-process")
        .connect_with_connector(tower::service_fn(move |_| {
            let io = client_io.take();
            async move {
                io.map(TokioIo::new)
                    .ok_or(std::io::Error::other("one connection"))
            }
        }))
        .await
        .unwrap();
    (channel, backend)
}

fn sample_request(target: ForwardTarget, kind: CommandKind) -> ForwardCommandRequest {
    let payload_json = if kind.is_unit() {
        Vec::new()
    } else {
        br#"{"example":true}"#.to_vec()
    };
    ForwardCommandRequest {
        request_id: REQUEST_ID,
        session_id: AgentSessionId::new_from_uuid(SESSION_ID),
        target,
        command: CommandEnvelope { kind, payload_json },
    }
}

#[test]
fn peer_identity_matches_environment_spiffe_format() {
    assert_eq!(
        peer_identity(SpiffeEnvironment::Local),
        "spiffe://macro.com/local/agent-harness-service"
    );
    assert_eq!(
        peer_identity(SpiffeEnvironment::Dev),
        "spiffe://macro.com/dev/agent-harness-service"
    );
    assert_eq!(
        peer_identity(SpiffeEnvironment::Prd),
        "spiffe://macro.com/prd/agent-harness-service"
    );
}

#[test]
fn proto_round_trips_every_command_kind_target_and_outcome() {
    let targets = [
        ForwardTarget::Replica(ReplicaId::from_uuid(REPLICA_ID)),
        ForwardTarget::Harness(HarnessId::new_from_uuid(HARNESS_ID)),
    ];
    for target in targets {
        for &kind in CommandKind::ALL {
            let request = sample_request(target, kind);
            let wire = proto::ForwardCommandRequest::from(request.clone());
            let decoded = ForwardCommandRequest::try_from(wire).unwrap();
            assert_eq!(decoded, request);
        }
    }
    for outcome in [CommandOutcome::Completed, CommandOutcome::Queued] {
        let wire = proto::ForwardCommandResponse::from(outcome);
        let decoded = CommandOutcome::try_from(wire).unwrap();
        assert_eq!(decoded, outcome);
    }
}

#[test]
fn proto_refuses_missing_sentinel_or_mismatched_fields() {
    let valid_replica = sample_request(
        ForwardTarget::Replica(ReplicaId::from_uuid(REPLICA_ID)),
        CommandKind::Delete,
    );
    let mut missing_request_id = proto::ForwardCommandRequest::from(valid_replica.clone());
    missing_request_id.request_id = None;
    assert!(ForwardCommandRequest::try_from(missing_request_id).is_err());

    let mut nil_session = proto::ForwardCommandRequest::from(valid_replica.clone());
    nil_session.session_id = Some(Uuid::nil().to_string());
    assert!(ForwardCommandRequest::try_from(nil_session).is_err());

    let mut max_replica = proto::ForwardCommandRequest::from(valid_replica.clone());
    max_replica.target = Some(proto::forward_command_request::Target::ReplicaId(
        Uuid::max().to_string(),
    ));
    assert!(ForwardCommandRequest::try_from(max_replica).is_err());

    let mut missing_target = proto::ForwardCommandRequest::from(valid_replica.clone());
    missing_target.target = None;
    assert!(ForwardCommandRequest::try_from(missing_target).is_err());

    let mut missing_command = proto::ForwardCommandRequest::from(valid_replica.clone());
    missing_command.command = None;
    assert!(ForwardCommandRequest::try_from(missing_command).is_err());

    let mut unspecified_kind = proto::ForwardCommandRequest::from(valid_replica.clone());
    unspecified_kind.command = Some(proto::CommandEnvelope {
        kind: proto::CommandKind::Unspecified.into(),
        payload_json: Vec::new(),
    });
    assert!(ForwardCommandRequest::try_from(unspecified_kind).is_err());

    let mut unit_with_payload = proto::ForwardCommandRequest::from(valid_replica);
    unit_with_payload.command = Some(proto::CommandEnvelope {
        kind: proto::CommandKind::Delete.into(),
        payload_json: b"{}".to_vec(),
    });
    assert!(ForwardCommandRequest::try_from(unit_with_payload).is_err());

    let structured_empty_payload = proto::CommandEnvelope {
        kind: proto::CommandKind::Deliver.into(),
        payload_json: Vec::new(),
    };
    assert!(CommandEnvelope::try_from(structured_empty_payload).is_err());

    assert!(
        CommandOutcome::try_from(proto::ForwardCommandResponse {
            outcome: proto::CommandOutcome::Unspecified.into(),
        })
        .is_err()
    );
}

#[tokio::test]
async fn authorized_peer_receives_completed_and_queued_outcomes_over_duplex() {
    for expected in [CommandOutcome::Completed, CommandOutcome::Queued] {
        let (channel, backend) = connect(Some(ALLOWED), Ok(expected)).await;
        let client = AgentHarnessRpcClient::over_channel(channel);
        let outcome = client
            .forward_command(sample_request(
                ForwardTarget::Replica(ReplicaId::from_uuid(REPLICA_ID)),
                CommandKind::Deliver,
            ))
            .await
            .unwrap();
        assert_eq!(outcome, expected);
        assert_eq!(backend.call_count(), 1);
    }
}

#[tokio::test]
async fn typed_domain_errors_round_trip_over_wire() {
    for code in [
        ErrorCode::InvalidArgument,
        ErrorCode::NotOwner,
        ErrorCode::Draining,
        ErrorCode::Disconnected,
        ErrorCode::NotFound,
        ErrorCode::ManagedElsewhere,
        ErrorCode::FencedOut,
        ErrorCode::Forbidden,
        ErrorCode::Archived,
        ErrorCode::AdmissionAllowanceExhausted,
        ErrorCode::AdmissionFreeAllowanceExhausted,
        ErrorCode::AdmissionOverageLimitReached,
        ErrorCode::AdmissionOveragePaymentFailed,
        ErrorCode::AdmissionUnavailable,
        ErrorCode::QueuedControlNotFound,
        ErrorCode::QueuedControlNotEditable,
        ErrorCode::EmptyQueuedPrompt,
        ErrorCode::ControlQueueFull,
        ErrorCode::PermissionRequestNotFound,
        ErrorCode::PermissionOptionUnknown,
        ErrorCode::ElicitationNotPending,
        ErrorCode::NoRuntimeAccess,
        ErrorCode::RuntimeUnavailable,
        ErrorCode::Handshake,
        ErrorCode::CursorNotConnected,
        ErrorCode::RepositoryUnavailable,
        ErrorCode::Failed,
    ] {
        let (channel, _) = connect(Some(ALLOWED), Err(code)).await;
        let client = AgentHarnessRpcClient::over_channel(channel);
        let error = client
            .forward_command(sample_request(
                ForwardTarget::Harness(HarnessId::new_from_uuid(HARNESS_ID)),
                CommandKind::DrainNotifications,
            ))
            .await
            .unwrap_err();
        assert_eq!(error.code(), Some(code));
    }
}

#[tokio::test]
async fn unauthorized_callers_get_bare_permission_denied_before_handler_runs() {
    for identity in [
        None,
        Some("spiffe://macro.com/dev/authentication-service"),
        Some("spiffe://macro.com/dev/document-storage-service"),
        Some("spiffe://macro.com/dev/email-service"),
    ] {
        let (channel, backend) = connect(identity, Ok(CommandOutcome::Completed)).await;
        let client = AgentHarnessRpcClient::over_channel(channel);
        let error = client
            .forward_command(sample_request(
                ForwardTarget::Replica(ReplicaId::from_uuid(REPLICA_ID)),
                CommandKind::Delete,
            ))
            .await
            .unwrap_err();
        assert_eq!(error.grpc_code(), tonic::Code::PermissionDenied);
        assert!(
            matches!(
                error,
                RpcError::Status {
                    code: tonic::Code::PermissionDenied,
                    ..
                }
            ),
            "disallowed peer must receive bare PERMISSION_DENIED with no domain ErrorInfo, got {error:?}"
        );
        assert_eq!(backend.call_count(), 0);
    }
}

#[tokio::test]
async fn malformed_wire_request_returns_invalid_argument_without_calling_handler() {
    let (channel, backend) = connect(Some(ALLOWED), Ok(CommandOutcome::Completed)).await;
    let mut raw = proto::command_forwarding_client::CommandForwardingClient::new(channel);
    let status = raw
        .forward_command(proto::ForwardCommandRequest {
            request_id: Some("not-a-uuid".into()),
            session_id: Some(SESSION_ID.to_string()),
            target: Some(proto::forward_command_request::Target::ReplicaId(
                REPLICA_ID.to_string(),
            )),
            command: Some(proto::CommandEnvelope {
                kind: proto::CommandKind::Delete.into(),
                payload_json: Vec::new(),
            }),
        })
        .await
        .unwrap_err();
    assert_eq!(status.code(), tonic::Code::InvalidArgument);
    assert_eq!(
        error_code::<AgentHarnessErrors>(&status),
        Some(ErrorCode::InvalidArgument)
    );
    assert_eq!(backend.call_count(), 0);
}
