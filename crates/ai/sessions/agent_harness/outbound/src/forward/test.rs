use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use agent_fold_core::model::TurnSignal;
use agent_harness_core::error::HarnessError;
use agent_harness_core::model::{
    AgentKind, AgentRuntimeConfig, CommandOutcome, DeliverAction, HarnessCommand, MentionOrigin,
    OpenSession, SessionOrigin, ToolApprovalChange,
};
use agent_harness_core::ports::{CommandForwarder as _, CommandTarget};
use agent_harness_rpc::{
    CommandEnvelope, CommandForwarding, CommandKind, CommandOutcome as RpcOutcome, ErrorCode,
    ErrorResponse, ForwardCommandRequest, ForwardTarget,
};
use agent_runtime_protocol_core::action::{AgentAction, AgentActionId};
use agent_session_core::error::AgentSessionError;
use agent_session_core::model::{
    AgentMcpServers, AgentSessionId, PrompterKind, ReplicaAddress, ReplicaId, SandboxSize,
    SessionToolPresentation,
};
use ai_billing_core::{AiAdmissionError, DenyReason};
use bot_id::BotId;
use harness_id::HarnessId;
use macro_rpc::server::{ServerBuilder, ServerSettings, SpiffeEnvironment};
use macro_rpc::test_support::InternalRpcAuthority;
use macro_user_id::user_id::MacroUserIdStr;
use messages_core::models::MessageParent;
use tokio::net::TcpListener;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use super::*;

#[test]
fn peer_address_validation_accepts_private_cgnat_ula_and_loopback_in_local_policy() {
    for valid in [
        "https://10.0.1.7:8449",
        "https://172.16.42.9:8449",
        "https://192.168.10.20:8449",
        "https://100.64.1.5:8449",
        "https://127.0.0.1:8449",
        "https://[fd00::1]:8449",
        "https://[::1]:8449",
    ] {
        let parsed =
            validate_peer_address(valid, PeerAddressPolicy::local(8449)).unwrap_or_else(|err| {
                panic!("expected {valid} to be accepted in local policy, got {err}")
            });
        assert_eq!(parsed.as_url(), valid);
        assert_eq!(parsed.socket_addr().port(), 8449);
    }
}

#[test]
fn peer_address_validation_rejects_loopback_in_deployed_policy() {
    for private in [
        "https://10.0.1.7:8449",
        "https://172.16.42.9:8449",
        "https://192.168.10.20:8449",
        "https://100.64.1.5:8449",
        "https://[fd00::1]:8449",
    ] {
        validate_peer_address(private, PeerAddressPolicy::deployed(8449)).unwrap_or_else(|err| {
            panic!("expected {private} to be accepted in deployed policy, got {err}")
        });
    }

    for loopback in [
        "https://127.0.0.1:8449",
        "https://127.0.0.2:8449",
        "https://[::1]:8449",
    ] {
        let err = validate_peer_address(loopback, PeerAddressPolicy::deployed(8449))
            .expect_err("loopback must be rejected in deployed (dev/prod) policy");
        assert!(
            matches!(err, InvalidPeerAddress::DisallowedIp(_)),
            "expected DisallowedIp for {loopback}, got {err:?}"
        );
    }
}

#[test]
fn peer_address_validation_rejects_ssrf_public_imds_dns_http_wrong_port_and_extra_parts() {
    let cases = [
        ("http://10.0.1.7:8449", "http scheme"),
        ("https://example.com:8449", "DNS hostname"),
        ("https://localhost:8449", "localhost DNS name"),
        ("https://8.8.8.8:8449", "public IPv4"),
        ("https://1.1.1.1:8449", "public IPv4"),
        ("https://169.254.169.254:8449", "AWS IMDS link-local IPv4"),
        ("https://0.0.0.0:8449", "unspecified IPv4"),
        ("https://224.0.0.1:8449", "multicast IPv4"),
        ("https://255.255.255.255:8449", "broadcast IPv4"),
        ("https://[fe80::1]:8449", "link-local IPv6"),
        ("https://[::]:8449", "unspecified IPv6"),
        ("https://[ff02::1]:8449", "multicast IPv6"),
        ("https://[2606:4700:4700::1111]:8449", "public IPv6"),
        ("https://[::ffff:10.0.1.7]:8449", "IPv4-mapped IPv6"),
        ("https://10.0.1.7:8448", "wrong port"),
        ("https://10.0.1.7:443", "wrong port 443"),
        ("https://10.0.1.7", "missing explicit port"),
        ("https://user:pass@10.0.1.7:8449", "userinfo"),
        ("https://user@10.0.1.7:8449", "username"),
        ("https://10.0.1.7:8449/extra", "path"),
        ("https://10.0.1.7:8449/", "trailing slash"),
        ("https://10.0.1.7:8449?a=1", "query"),
        ("https://10.0.1.7:8449#frag", "fragment"),
        ("not-a-url", "malformed URL"),
    ];
    for (raw, label) in cases {
        assert!(
            validate_peer_address(raw, PeerAddressPolicy::local(8449)).is_err(),
            "expected {label} ({raw}) to be rejected"
        );
    }
}

#[test]
fn advertised_address_validation_enforces_listener_address_family() {
    let ipv4_listener: SocketAddr = "0.0.0.0:8449".parse().unwrap();
    let ipv6_listener: SocketAddr = "[::]:8449".parse().unwrap();

    assert!(
        validate_advertised_address_for_listener(
            "https://10.0.1.7:8449",
            ipv4_listener,
            PeerAddressPolicy::deployed(8449),
        )
        .is_ok()
    );
    assert_eq!(
        validate_advertised_address_for_listener(
            "https://[fd00::1]:8449",
            ipv4_listener,
            PeerAddressPolicy::deployed(8449),
        ),
        Err(InvalidPeerAddress::AddressFamilyMismatch {
            address: "IPv6",
            listener: "IPv4",
        })
    );
    assert_eq!(
        validate_advertised_address_for_listener(
            "https://[::1]:8449",
            ipv4_listener,
            PeerAddressPolicy::local(8449),
        ),
        Err(InvalidPeerAddress::AddressFamilyMismatch {
            address: "IPv6",
            listener: "IPv4",
        })
    );

    assert!(
        validate_advertised_address_for_listener(
            "https://[fd00::1]:8449",
            ipv6_listener,
            PeerAddressPolicy::deployed(8449),
        )
        .is_ok()
    );
    assert_eq!(
        validate_advertised_address_for_listener(
            "https://10.0.1.7:8449",
            ipv6_listener,
            PeerAddressPolicy::deployed(8449),
        ),
        Err(InvalidPeerAddress::AddressFamilyMismatch {
            address: "IPv4",
            listener: "IPv6",
        })
    );
}

#[tokio::test]
async fn discover_replica_address_matches_ipv4_listener_for_ipv4_localhost_and_bracketed_ipv6() {
    let ipv4_listener: SocketAddr = "0.0.0.0:8449".parse().unwrap();
    let local_policy = PeerAddressPolicy::local(8449);
    let deployed_policy = PeerAddressPolicy::deployed(8449);

    // IPv4 literal database URL -> IPv4 loopback on local policy.
    let from_v4 = discover_replica_address(
        "postgres://127.0.0.1:5432/macro",
        ipv4_listener,
        local_policy,
    )
    .await
    .expect("IPv4 literal discovery should succeed");
    assert!(from_v4.socket_addr().is_ipv4());
    assert_eq!(from_v4.as_url(), "https://127.0.0.1:8449");

    // Dual-stack `localhost` -> must pick IPv4 (never IPv6 [::1]) for IPv4 listener.
    let from_localhost = discover_replica_address(
        "postgres://localhost:5432/macro",
        ipv4_listener,
        local_policy,
    )
    .await
    .expect("localhost discovery should select IPv4 for IPv4 listener");
    assert!(from_localhost.socket_addr().is_ipv4());
    assert_eq!(from_localhost.as_url(), "https://127.0.0.1:8449");

    // Bracketed IPv6 loopback literal -> url::Host::Ipv6 avoids bracket bug and maps
    // to IPv4 loopback in local mode so it matches the IPv4 listener.
    let from_v6_loopback =
        discover_replica_address("postgres://[::1]:5432/macro", ipv4_listener, local_policy)
            .await
            .expect("bracketed IPv6 loopback should map to IPv4 loopback on IPv4 listener");
    assert!(from_v6_loopback.socket_addr().is_ipv4());
    assert_eq!(from_v6_loopback.as_url(), "https://127.0.0.1:8449");

    // Non-loopback IPv6 database URL against an IPv4-only listener must fail cleanly
    // rather than advertising an unreachable IPv6 peer address.
    assert!(
        discover_replica_address(
            "postgres://[fd00::1]:5432/macro",
            ipv4_listener,
            deployed_policy
        )
        .await
        .is_err()
    );

    // Loopback database URL in deployed (dev/prod) policy must be rejected.
    assert!(
        discover_replica_address(
            "postgres://127.0.0.1:5432/macro",
            ipv4_listener,
            deployed_policy
        )
        .await
        .is_err()
    );
}

fn sample_user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|user@example.com".to_owned()).unwrap()
}

fn sample_open_session() -> OpenSession {
    OpenSession {
        bot_id: BotId::TEST_A,
        runtime: AgentRuntimeConfig {
            kind: AgentKind::InMemory,
            model: "anthropic/claude-sonnet-5-5".to_owned(),
            harness: "macro-inmem".to_owned(),
            instructions: "be helpful".to_owned(),
            mcp_servers: AgentMcpServers::OwnerConnections,
        },
        origin: SessionOrigin::Mention(MentionOrigin {
            parent: MessageParent::Channel(macro_uuid::Uuid::new_v4()),
            thread_id: macro_uuid::Uuid::new_v4(),
            message_id: macro_uuid::Uuid::new_v4(),
            sender: sample_user(),
            content: "hello".to_owned(),
            attachments: Vec::new(),
            context: None,
            reply_placement: agent_harness_core::model::ReplyPlacement::Thread,
            trigger_origin: trigger_context::TriggerOrigin::Unknown,
        }),
    }
}

#[test]
fn command_codec_round_trips_every_forwardable_command_and_rejects_internal_only() {
    let commands = vec![
        HarnessCommand::DrainNotifications,
        HarnessCommand::DispatchWaiting,
        HarnessCommand::ConversationMessage(sample_open_session()),
        HarnessCommand::PresentTool {
            actor: sample_user(),
            presentation: SessionToolPresentation {
                tool_call_id: "call-1".to_owned(),
                title: "summary".to_owned(),
                raw_input: serde_json::json!({"ok": true}),
                raw_output: serde_json::json!({"done": true}),
            },
        },
        HarnessCommand::Open(sample_open_session()),
        HarnessCommand::Deliver(DeliverAction::prompt(
            AgentAction::prompt("run checks"),
            Some(sample_user()),
            None,
        )),
        HarnessCommand::EditQueued {
            action_id: AgentActionId::mint(),
            prompt: "updated prompt".to_owned(),
            actor: Some(sample_user()),
            prompter: PrompterKind::User,
        },
        HarnessCommand::RemoveQueued {
            action_id: AgentActionId::mint(),
            actor: Some(sample_user()),
        },
        HarnessCommand::SteerQueued {
            action_id: AgentActionId::mint(),
            actor: Some(sample_user()),
        },
        HarnessCommand::ToolApproval(ToolApprovalChange::Settled {
            approval_id: "approval-1".to_owned(),
        }),
        HarnessCommand::SetSandboxSize(SandboxSize::Large),
        HarnessCommand::Delete,
        HarnessCommand::Reattach,
        HarnessCommand::AttachAdopted,
    ];

    for command in commands {
        let envelope = encode_command(&command).expect("forwardable command encodes");
        let decoded = decode_command(&envelope).expect("encoded command decodes");
        assert_eq!(command_kind(&decoded), Some(envelope.kind));
    }

    // Internal-only commands must NEVER encode or decode across the wire.
    let internal_only = vec![
        HarnessCommand::Turn(TurnSignal::Progressed {
            turn: agent_fold_core::model::TurnId(1),
            action_id: None,
            phase: None,
            segments: Vec::new(),
        }),
        HarnessCommand::SessionStopped {
            reason: "exited".to_owned(),
        },
        HarnessCommand::RuntimeCredential { stale: true },
    ];
    for command in &internal_only {
        assert!(encode_command(command).is_err());
        let forged = CommandEnvelope {
            kind: CommandKind::Deliver,
            payload_json: serde_json::to_vec(command).unwrap(),
        };
        let err = decode_command(&forged).expect_err("forged internal command must be rejected");
        assert_eq!(err.code, ErrorCode::InvalidArgument);
    }

    // Kind vs payload mismatch must also be rejected as InvalidArgument.
    let mismatched = CommandEnvelope {
        kind: CommandKind::EditQueued,
        payload_json: serde_json::to_vec(&HarnessCommand::SetSandboxSize(SandboxSize::Default))
            .unwrap(),
    };
    let err = decode_command(&mismatched).expect_err("mismatched kind must be rejected");
    assert_eq!(err.code, ErrorCode::InvalidArgument);
}

#[test]
fn error_codec_preserves_every_typed_domain_error() {
    let session = AgentSessionId::TEST_A;
    let cases: Vec<(HarnessError, ErrorCode)> = vec![
        (HarnessError::NotOwner(session), ErrorCode::NotOwner),
        (
            HarnessError::Session(AgentSessionError::Draining(session)),
            ErrorCode::Draining,
        ),
        (HarnessError::Disconnected(session), ErrorCode::Disconnected),
        (
            HarnessError::Session(AgentSessionError::NotFound(session)),
            ErrorCode::NotFound,
        ),
        (
            HarnessError::Session(AgentSessionError::ManagedElsewhere(session)),
            ErrorCode::ManagedElsewhere,
        ),
        (
            HarnessError::Session(AgentSessionError::FencedOut(session)),
            ErrorCode::FencedOut,
        ),
        (
            HarnessError::Session(AgentSessionError::Forbidden),
            ErrorCode::Forbidden,
        ),
        (
            HarnessError::Session(AgentSessionError::Archived(session)),
            ErrorCode::Archived,
        ),
        (
            HarnessError::Admission(AiAdmissionError::Denied(DenyReason::AllowanceExhausted)),
            ErrorCode::AdmissionAllowanceExhausted,
        ),
        (
            HarnessError::Admission(AiAdmissionError::Denied(DenyReason::FreeAllowanceExhausted)),
            ErrorCode::AdmissionFreeAllowanceExhausted,
        ),
        (
            HarnessError::Admission(AiAdmissionError::Denied(DenyReason::OverageLimitReached)),
            ErrorCode::AdmissionOverageLimitReached,
        ),
        (
            HarnessError::Admission(AiAdmissionError::Denied(DenyReason::OveragePaymentFailed)),
            ErrorCode::AdmissionOveragePaymentFailed,
        ),
        (
            HarnessError::Admission(AiAdmissionError::Unavailable),
            ErrorCode::AdmissionUnavailable,
        ),
        (
            HarnessError::Session(AgentSessionError::QueuedControlNotFound),
            ErrorCode::QueuedControlNotFound,
        ),
        (
            HarnessError::Session(AgentSessionError::QueuedControlNotEditable),
            ErrorCode::QueuedControlNotEditable,
        ),
        (
            HarnessError::Session(AgentSessionError::EmptyQueuedPrompt),
            ErrorCode::EmptyQueuedPrompt,
        ),
        (
            HarnessError::Session(AgentSessionError::ControlQueueFull(session)),
            ErrorCode::ControlQueueFull,
        ),
        (
            HarnessError::Session(AgentSessionError::PermissionRequestNotFound(session)),
            ErrorCode::PermissionRequestNotFound,
        ),
        (
            HarnessError::Session(AgentSessionError::PermissionOptionUnknown(session)),
            ErrorCode::PermissionOptionUnknown,
        ),
        (
            HarnessError::Session(AgentSessionError::ElicitationNotPending(session)),
            ErrorCode::ElicitationNotPending,
        ),
        (
            HarnessError::Session(AgentSessionError::NoRuntimeAccess(
                "workspace policy denies runtime access".to_owned(),
            )),
            ErrorCode::NoRuntimeAccess,
        ),
        (
            HarnessError::Session(AgentSessionError::RuntimeUnavailable(
                "conversation context stayed busy; retry admission",
            )),
            ErrorCode::RuntimeUnavailable,
        ),
        (
            HarnessError::Handshake("the runtime did not load the adopted session".to_owned()),
            ErrorCode::Handshake,
        ),
        (
            HarnessError::Session(AgentSessionError::Handshake(
                "timed out waiting for the runtime to load the adopted session".to_owned(),
            )),
            ErrorCode::Handshake,
        ),
        (
            HarnessError::CursorNotConnected,
            ErrorCode::CursorNotConnected,
        ),
        (
            HarnessError::RepositoryUnavailable,
            ErrorCode::RepositoryUnavailable,
        ),
    ];

    for (domain_error, expected_code) in cases {
        let rpc_response = error_to_rpc(&domain_error);
        assert_eq!(rpc_response.code, expected_code);
        let mapped_back = rpc_error_to_harness(
            session,
            agent_harness_rpc::AgentHarnessRpcError::Service {
                code: rpc_response.code,
                message: rpc_response.message.into_owned(),
            },
        );
        assert_eq!(error_to_rpc(&mapped_back).code, expected_code);
    }

    // Verify user-facing NoRuntimeAccess reason text survives verbatim across the wire.
    let denied = HarnessError::Session(AgentSessionError::NoRuntimeAccess(
        "runtime access disabled by team admin".to_owned(),
    ));
    let rpc_response = error_to_rpc(&denied);
    let mapped_back = rpc_error_to_harness(
        session,
        agent_harness_rpc::AgentHarnessRpcError::Service {
            code: rpc_response.code,
            message: rpc_response.message.into_owned(),
        },
    );
    assert!(
        matches!(
            mapped_back,
            HarnessError::Session(AgentSessionError::NoRuntimeAccess(ref reason))
                if reason == "runtime access disabled by team admin"
        ),
        "expected NoRuntimeAccess reason to survive verbatim, got {mapped_back:?}"
    );

    // Verify RuntimeUnavailable preserves known static reasons and defaults cleanly.
    let unavailable = HarnessError::Session(AgentSessionError::RuntimeUnavailable(
        "conversation context stayed busy; retry admission",
    ));
    let rpc_response = error_to_rpc(&unavailable);
    let mapped_back = rpc_error_to_harness(
        session,
        agent_harness_rpc::AgentHarnessRpcError::Service {
            code: rpc_response.code,
            message: rpc_response.message.into_owned(),
        },
    );
    assert!(
        matches!(
            mapped_back,
            HarnessError::Session(AgentSessionError::RuntimeUnavailable(
                "conversation context stayed busy; retry admission"
            ))
        ),
        "expected RuntimeUnavailable static reason to round-trip, got {mapped_back:?}"
    );
    let unknown_unavailable = rpc_error_to_harness(
        session,
        agent_harness_rpc::AgentHarnessRpcError::Service {
            code: ErrorCode::RuntimeUnavailable,
            message: "unexpected future reason".to_owned(),
        },
    );
    assert!(
        matches!(
            unknown_unavailable,
            HarnessError::Session(AgentSessionError::RuntimeUnavailable(
                "the agent runtime is temporarily unavailable; please retry"
            ))
        ),
        "expected unrecognized RuntimeUnavailable reason to fall back to static default, got {unknown_unavailable:?}"
    );

    // Verify Handshake preserves known adopt reasons verbatim and sanitizes unknown reasons.
    for reason in [
        "the runtime did not load the adopted session",
        "timed out waiting for the runtime to load the adopted session",
    ] {
        let rpc_response = error_to_rpc(&HarnessError::Handshake(reason.to_owned()));
        assert_eq!(rpc_response.code, ErrorCode::Handshake);
        let mapped_back = rpc_error_to_harness(
            session,
            agent_harness_rpc::AgentHarnessRpcError::Service {
                code: rpc_response.code,
                message: rpc_response.message.into_owned(),
            },
        );
        assert!(
            matches!(mapped_back, HarnessError::Handshake(ref msg) if msg == reason),
            "expected Handshake reason {reason:?} to round-trip, got {mapped_back:?}"
        );
    }
    let sanitized_handshake = error_to_rpc(&HarnessError::Handshake(
        "internal detail with secret".to_owned(),
    ));
    assert_eq!(sanitized_handshake.code, ErrorCode::Handshake);
    assert_eq!(sanitized_handshake.message, "the runtime handshake failed");
}

#[derive(Clone, Default)]
struct InMemoryPeers {
    replicas: Arc<Mutex<HashMap<ReplicaId, ResolvedPeer>>>,
    harnesses: Arc<Mutex<HashMap<HarnessId, ResolvedPeer>>>,
}

impl InMemoryPeers {
    fn set_replica(&self, replica: ReplicaId, address: Option<ReplicaAddress>) {
        self.replicas
            .lock()
            .unwrap()
            .insert(replica, ResolvedPeer { replica, address });
    }

    fn set_harness(&self, harness: HarnessId, replica: ReplicaId, address: Option<ReplicaAddress>) {
        self.harnesses
            .lock()
            .unwrap()
            .insert(harness, ResolvedPeer { replica, address });
    }
}

impl PeerResolver for InMemoryPeers {
    async fn resolve_replica(
        &self,
        replica: ReplicaId,
    ) -> std::result::Result<Option<ResolvedPeer>, rootcause::Report> {
        Ok(self.replicas.lock().unwrap().get(&replica).cloned())
    }

    async fn resolve_harness(
        &self,
        harness: HarnessId,
    ) -> std::result::Result<Option<ResolvedPeer>, rootcause::Report> {
        Ok(self.harnesses.lock().unwrap().get(&harness).cloned())
    }
}

#[derive(Clone, Default)]
struct CountingFallback {
    calls: Arc<AtomicUsize>,
}

impl agent_harness_core::ports::CommandForwarder for CountingFallback {
    async fn forward(
        &self,
        _session: AgentSessionId,
        _command: HarnessCommand,
        _target: CommandTarget,
    ) -> agent_harness_core::error::Result<CommandOutcome> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(CommandOutcome::Completed)
    }
}

type HandlerFn = Arc<
    dyn Fn(
            ForwardCommandRequest,
            HarnessCommand,
        ) -> futures::future::BoxFuture<'static, Result<RpcOutcome, ErrorResponse>>
        + Send
        + Sync,
>;

struct TestReplicaServer {
    handler: HandlerFn,
    draining: CancellationToken,
}

impl CommandForwarding for TestReplicaServer {
    type Error = ErrorResponse;

    async fn forward_command(
        &self,
        request: ForwardCommandRequest,
    ) -> Result<RpcOutcome, ErrorResponse> {
        if self.draining.is_cancelled() {
            return Err(ErrorResponse::new(
                ErrorCode::Draining,
                "target replica is draining",
            ));
        }
        let command = decode_command(&request.command)?;
        (self.handler)(request, command).await
    }
}

struct RunningReplica {
    addr: SocketAddr,
    draining: CancellationToken,
    shutdown: CancellationToken,
    tasks: TaskTracker,
}

async fn spawn_mtls_replica(
    creds: &macro_rpc::tls::InternalRpcCredentials,
    handler: HandlerFn,
) -> RunningReplica {
    let tls = macro_rpc::tls::server_config(
        &creds.ca_bundle_pem,
        &creds.certificate_pem,
        &creds.private_key_pem,
    )
    .expect("valid server TLS config");
    let draining = CancellationToken::new();
    let shutdown = CancellationToken::new();
    let tasks = TaskTracker::new();
    let settings = ServerSettings {
        max_connection_age_grace: Duration::from_secs(5),
        ..Default::default()
    };
    let server = agent_harness_rpc::server::add_service(
        ServerBuilder::new(settings),
        Arc::new(TestReplicaServer {
            handler,
            draining: draining.clone(),
        }),
    )
    .build()
    .await
    .expect("build rpc server");
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    tasks.spawn(server.serve_tls(listener, Arc::new(tls), tasks.clone(), shutdown.clone()));
    tasks.close();
    RunningReplica {
        addr,
        draining,
        shutdown,
        tasks,
    }
}

#[tokio::test]
async fn two_replica_mtls_happy_path_replica_and_harness_targets_return_real_outcomes() {
    let ca = InternalRpcAuthority::generate().unwrap();
    let identity = agent_harness_rpc::peer_identity(SpiffeEnvironment::Local);
    let creds_a = ca.issue(&identity).unwrap();
    let creds_b = ca.issue(&identity).unwrap();

    let replica_a = ReplicaId::mint();
    let replica_b = ReplicaId::mint();
    let harness_id = HarnessId::new_from_uuid(macro_uuid::Uuid::new_v4());

    let seen = Arc::new(Mutex::new(Vec::<(ForwardTarget, CommandKind)>::new()));
    let seen_clone = Arc::clone(&seen);
    let server_b = spawn_mtls_replica(
        &creds_b,
        Arc::new(move |req, cmd| {
            let seen = Arc::clone(&seen_clone);
            Box::pin(async move {
                let kind = command_kind(&cmd).unwrap();
                seen.lock().unwrap().push((req.target, kind));
                match kind {
                    CommandKind::Deliver => Ok(RpcOutcome::Queued),
                    _ => Ok(RpcOutcome::Completed),
                }
            })
        }),
    )
    .await;

    let peers = InMemoryPeers::default();
    let addr_b = format_replica_address(server_b.addr);
    peers.set_replica(replica_b, Some(addr_b.clone()));
    peers.set_harness(harness_id, replica_b, Some(addr_b));

    let forwarder = RpcCommandForwarder::<_, CountingFallback>::new(
        replica_a,
        None,
        peers,
        creds_a,
        identity,
        PeerAddressPolicy::test_any_port(),
    );

    // 1. Replica target: Deliver returns Queued synchronously!
    let deliver = HarnessCommand::Deliver(DeliverAction::prompt(
        AgentAction::prompt("hello peer"),
        Some(sample_user()),
        None,
    ));
    let outcome = forwarder
        .forward(
            AgentSessionId::TEST_A,
            deliver,
            CommandTarget::Replica(replica_b),
        )
        .await
        .unwrap();
    assert_eq!(outcome, CommandOutcome::Queued);

    // 2. Replica target: EditQueued and Delete return Completed synchronously!
    let edit = HarnessCommand::EditQueued {
        action_id: AgentActionId::mint(),
        prompt: "edited".to_owned(),
        actor: Some(sample_user()),
        prompter: PrompterKind::User,
    };
    assert_eq!(
        forwarder
            .forward(
                AgentSessionId::TEST_A,
                edit,
                CommandTarget::Replica(replica_b)
            )
            .await
            .unwrap(),
        CommandOutcome::Completed
    );
    assert_eq!(
        forwarder
            .forward(
                AgentSessionId::TEST_A,
                HarnessCommand::Delete,
                CommandTarget::Replica(replica_b),
            )
            .await
            .unwrap(),
        CommandOutcome::Completed
    );

    // 3. Harness target: DrainNotifications routes via harness_runtime_connection!
    assert_eq!(
        forwarder
            .forward(
                AgentSessionId::TEST_B,
                HarnessCommand::DrainNotifications,
                CommandTarget::Harness(harness_id),
            )
            .await
            .unwrap(),
        CommandOutcome::Completed
    );

    // Channel cache reused the single connection to server_b.
    assert_eq!(forwarder.cached_peer_count(), 1);
    assert_eq!(seen.lock().unwrap().len(), 4);

    server_b.shutdown.cancel();
    server_b.tasks.wait().await;
}

#[tokio::test]
async fn two_replica_mtls_not_owner_reroutes_to_replica_c() {
    let ca = InternalRpcAuthority::generate().unwrap();
    let identity = agent_harness_rpc::peer_identity(SpiffeEnvironment::Local);
    let creds_a = ca.issue(&identity).unwrap();
    let creds_b = ca.issue(&identity).unwrap();
    let creds_c = ca.issue(&identity).unwrap();

    let replica_a = ReplicaId::mint();
    let replica_b = ReplicaId::mint();
    let replica_c = ReplicaId::mint();

    // Replica B no longer owns the session and answers NotOwner.
    let server_b = spawn_mtls_replica(
        &creds_b,
        Arc::new(|_, _| Box::pin(async { Err(ErrorResponse::new(ErrorCode::NotOwner, "moved")) })),
    )
    .await;
    // Replica C owns the session and executes it.
    let c_calls = Arc::new(AtomicUsize::new(0));
    let c_calls_clone = Arc::clone(&c_calls);
    let server_c = spawn_mtls_replica(
        &creds_c,
        Arc::new(move |_, _| {
            let calls = Arc::clone(&c_calls_clone);
            Box::pin(async move {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(RpcOutcome::Queued)
            })
        }),
    )
    .await;

    let peers = InMemoryPeers::default();
    peers.set_replica(replica_b, Some(format_replica_address(server_b.addr)));
    peers.set_replica(replica_c, Some(format_replica_address(server_c.addr)));

    let forwarder = RpcCommandForwarder::<_, CountingFallback>::new(
        replica_a,
        None,
        peers,
        creds_a,
        identity,
        PeerAddressPolicy::test_any_port(),
    );

    let err = forwarder
        .forward(
            AgentSessionId::TEST_A,
            HarnessCommand::Delete,
            CommandTarget::Replica(replica_b),
        )
        .await
        .expect_err("Replica B must return NotOwner");
    assert!(matches!(err, HarnessError::NotOwner(s) if s == AgentSessionId::TEST_A));

    // After re-reading ownership, Replica A forwards to Replica C and succeeds.
    let outcome = forwarder
        .forward(
            AgentSessionId::TEST_A,
            HarnessCommand::Delete,
            CommandTarget::Replica(replica_c),
        )
        .await
        .expect("Replica C executes the command");
    assert_eq!(outcome, CommandOutcome::Queued);
    assert_eq!(c_calls.load(Ordering::SeqCst), 1);

    server_b.shutdown.cancel();
    server_c.shutdown.cancel();
    server_b.tasks.wait().await;
    server_c.tasks.wait().await;
}

#[tokio::test]
async fn wrong_spiffe_caller_is_rejected_with_bare_permission_denied_over_real_mtls() {
    let ca = InternalRpcAuthority::generate().unwrap();
    let harness_identity = agent_harness_rpc::peer_identity(SpiffeEnvironment::Local);
    let dss_creds = ca
        .issue("spiffe://macro.com/local/document-storage-service")
        .unwrap();
    let server_creds = ca.issue(&harness_identity).unwrap();

    let calls = Arc::new(AtomicUsize::new(0));
    let calls_clone = Arc::clone(&calls);
    let server = spawn_mtls_replica(
        &server_creds,
        Arc::new(move |_, _| {
            let calls = Arc::clone(&calls_clone);
            Box::pin(async move {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(RpcOutcome::Completed)
            })
        }),
    )
    .await;

    let client = agent_harness_rpc::client::AgentHarnessRpcClient::connect(
        format!("https://{}", server.addr),
        harness_identity,
        &dss_creds,
    )
    .unwrap();
    let error = client
        .forward_command(ForwardCommandRequest {
            request_id: macro_uuid::Uuid::new_v4(),
            session_id: AgentSessionId::TEST_A,
            target: ForwardTarget::Replica(ReplicaId::mint()),
            command: CommandEnvelope {
                kind: CommandKind::Delete,
                payload_json: Vec::new(),
            },
        })
        .await
        .expect_err("document-storage-service must be denied");

    assert!(
        matches!(
            error,
            agent_harness_rpc::AgentHarnessRpcError::Status { code, .. }
                if format!("{code:?}") == "PermissionDenied"
        ),
        "expected bare PERMISSION_DENIED, got {error:?}"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    server.shutdown.cancel();
    server.tasks.wait().await;
}

#[tokio::test]
async fn unreachable_peer_fails_cleanly_without_hanging_or_falling_back_to_redis() {
    let ca = InternalRpcAuthority::generate().unwrap();
    let identity = agent_harness_rpc::peer_identity(SpiffeEnvironment::Local);
    let creds = ca.issue(&identity).unwrap();

    // Bind and drop a listener to guarantee a closed loopback port.
    let closed_listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let dead_addr = closed_listener.local_addr().unwrap();
    drop(closed_listener);

    let replica_a = ReplicaId::mint();
    let replica_b = ReplicaId::mint();
    let peers = InMemoryPeers::default();
    peers.set_replica(replica_b, Some(format_replica_address(dead_addr)));
    let fallback = CountingFallback::default();

    let forwarder = RpcCommandForwarder::new(
        replica_a,
        None,
        peers,
        creds,
        identity,
        PeerAddressPolicy::test_any_port(),
    )
    .with_legacy_fallback(fallback.clone())
    .with_timeout(Duration::from_secs(2));

    let err = tokio::time::timeout(
        Duration::from_secs(3),
        forwarder.forward(
            AgentSessionId::TEST_A,
            HarnessCommand::Delete,
            CommandTarget::Replica(replica_b),
        ),
    )
    .await
    .expect("must not hang on closed peer")
    .expect_err("closed peer must fail");

    assert!(matches!(err, HarnessError::Forward(_)));
    assert_eq!(
        fallback.calls.load(Ordering::SeqCst),
        0,
        "MUST NEVER fall back to Redis when peer has an advertised address"
    );
    assert_eq!(
        forwarder.cached_peer_count(),
        0,
        "broken peer channel must be evicted from cache"
    );
}

#[tokio::test]
async fn rolling_deploy_fallback_runs_only_when_peer_address_is_none() {
    let ca = InternalRpcAuthority::generate().unwrap();
    let identity = agent_harness_rpc::peer_identity(SpiffeEnvironment::Local);
    let creds = ca.issue(&identity).unwrap();

    let replica_a = ReplicaId::mint();
    let old_peer = ReplicaId::mint();
    let peers = InMemoryPeers::default();
    peers.set_replica(old_peer, None);
    let fallback = CountingFallback::default();

    let forwarder = RpcCommandForwarder::new(
        replica_a,
        None,
        peers,
        creds,
        identity,
        PeerAddressPolicy::test_any_port(),
    )
    .with_legacy_fallback(fallback.clone());

    let outcome = forwarder
        .forward(
            AgentSessionId::TEST_A,
            HarnessCommand::Delete,
            CommandTarget::Replica(old_peer),
        )
        .await
        .expect("pre-rollout peer with NULL address uses legacy Redis fallback");

    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(fallback.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn graceful_shutdown_drains_in_flight_rpc_and_rejects_new_ones_with_draining() {
    let ca = InternalRpcAuthority::generate().unwrap();
    let identity = agent_harness_rpc::peer_identity(SpiffeEnvironment::Local);
    let creds_a = ca.issue(&identity).unwrap();
    let creds_b = ca.issue(&identity).unwrap();

    let replica_a = ReplicaId::mint();
    let replica_b = ReplicaId::mint();

    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let entered_clone = Arc::clone(&entered);
    let release_clone = Arc::clone(&release);
    let server_b = spawn_mtls_replica(
        &creds_b,
        Arc::new(move |_, _| {
            let entered = Arc::clone(&entered_clone);
            let release = Arc::clone(&release_clone);
            Box::pin(async move {
                entered.notify_one();
                release.notified().await;
                Ok(RpcOutcome::Completed)
            })
        }),
    )
    .await;

    let peers = InMemoryPeers::default();
    peers.set_replica(replica_b, Some(format_replica_address(server_b.addr)));
    let forwarder = Arc::new(RpcCommandForwarder::<_, CountingFallback>::new(
        replica_a,
        None,
        peers,
        creds_a,
        identity,
        PeerAddressPolicy::test_any_port(),
    ));

    // Start an in-flight RPC and wait until Replica B's handler is executing it.
    let in_flight_forwarder = Arc::clone(&forwarder);
    let in_flight = tokio::spawn(async move {
        in_flight_forwarder
            .forward(
                AgentSessionId::TEST_A,
                HarnessCommand::DrainNotifications,
                CommandTarget::Replica(replica_b),
            )
            .await
    });
    entered.notified().await;

    // Begin draining (before stopping accept loop) — new RPCs immediately get Draining!
    server_b.draining.cancel();
    let rejected = forwarder
        .forward(
            AgentSessionId::TEST_B,
            HarnessCommand::Delete,
            CommandTarget::Replica(replica_b),
        )
        .await
        .expect_err("new RPC during drain must be rejected");
    assert!(
        matches!(rejected, HarnessError::Session(AgentSessionError::Draining(s)) if s == AgentSessionId::TEST_B),
        "expected Draining error, got {rejected:?}"
    );

    // Signal server shutdown while in-flight call is still running, then release it.
    server_b.shutdown.cancel();
    release.notify_one();

    let outcome = in_flight
        .await
        .unwrap()
        .expect("in-flight RPC must drain cleanly");
    assert_eq!(outcome, CommandOutcome::Completed);
    server_b.tasks.wait().await;
}

#[tokio::test]
async fn peer_client_cache_eviction_above_max_peers_does_not_deadlock() {
    let ca = InternalRpcAuthority::generate().unwrap();
    let identity = agent_harness_rpc::peer_identity(SpiffeEnvironment::Local);
    let creds = ca.issue(&identity).unwrap();
    let forwarder = RpcCommandForwarder::<_, CountingFallback>::new(
        ReplicaId::mint(),
        None,
        InMemoryPeers::default(),
        creds,
        identity,
        PeerAddressPolicy::deployed(8449),
    );

    // Run on spawn_blocking inside a timeout so a DashMap shard self-deadlock
    // fails promptly instead of hanging the test runner.
    let forwarder_clone = forwarder.clone();
    let total_peers = super::rpc::MAX_CACHED_PEERS + 10;
    let final_count = tokio::time::timeout(
        Duration::from_secs(5),
        tokio::task::spawn_blocking(move || {
            for idx in 1..=total_peers {
                let octet = u8::try_from(idx).expect("peer index fits in u8");
                let addr = SocketAddr::from(([10, 0, 1, octet], 8449));
                let url = format!("https://{addr}");
                forwarder_clone
                    .client_for(addr, &url)
                    .expect("building cached peer client must succeed");
            }
            forwarder_clone.cached_peer_count()
        }),
    )
    .await
    .expect("evicting past MAX_CACHED_PEERS must not deadlock DashMap")
    .expect("eviction task must not panic");

    assert!(
        final_count <= super::rpc::MAX_CACHED_PEERS,
        "cached peer count {final_count} must stay bounded by MAX_CACHED_PEERS ({})",
        super::rpc::MAX_CACHED_PEERS
    );
    assert_eq!(final_count, super::rpc::MAX_CACHED_PEERS);
}

#[tokio::test]
async fn two_replica_mtls_attach_adopted_succeeds_and_propagates_disconnected_and_handshake_errors()
{
    let ca = InternalRpcAuthority::generate().unwrap();
    let identity = agent_harness_rpc::peer_identity(SpiffeEnvironment::Local);
    let creds_a = ca.issue(&identity).unwrap();
    let creds_b = ca.issue(&identity).unwrap();

    let replica_a = ReplicaId::mint();
    let replica_b = ReplicaId::mint();
    let live_harness = HarnessId::new_from_uuid(macro_uuid::Uuid::new_v4());
    let offline_harness = HarnessId::new_from_uuid(macro_uuid::Uuid::new_v4());
    let fail_handshake = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let fail_flag = Arc::clone(&fail_handshake);
    let seen_kinds = Arc::new(Mutex::new(Vec::<CommandKind>::new()));
    let seen_clone = Arc::clone(&seen_kinds);

    let server_b = spawn_mtls_replica(
        &creds_b,
        Arc::new(move |_req, cmd| {
            let fail = fail_flag.load(Ordering::SeqCst);
            let seen = Arc::clone(&seen_clone);
            Box::pin(async move {
                let kind = command_kind(&cmd).unwrap();
                seen.lock().unwrap().push(kind);
                if fail {
                    Err(ErrorResponse::new(
                        ErrorCode::Handshake,
                        "the runtime did not load the adopted session",
                    ))
                } else {
                    Ok(RpcOutcome::Completed)
                }
            })
        }),
    )
    .await;

    let peers = InMemoryPeers::default();
    let addr_b = format_replica_address(server_b.addr);
    peers.set_harness(live_harness, replica_b, Some(addr_b));

    let forwarder = RpcCommandForwarder::<_, CountingFallback>::new(
        replica_a,
        None,
        peers,
        creds_a,
        identity,
        PeerAddressPolicy::test_any_port(),
    );

    // 1. Offline harness -> Disconnected (never falsely Completed).
    let offline_err = forwarder
        .forward(
            AgentSessionId::TEST_A,
            HarnessCommand::AttachAdopted,
            CommandTarget::Harness(offline_harness),
        )
        .await
        .expect_err("offline harness must fail AttachAdopted");
    assert!(
        matches!(offline_err, HarnessError::Disconnected(id) if id == AgentSessionId::TEST_A),
        "expected Disconnected, got {offline_err:?}"
    );

    // 2. Connected harness on Replica B -> synchronous Completed via AttachAdopted RPC.
    let outcome = forwarder
        .forward(
            AgentSessionId::TEST_A,
            HarnessCommand::AttachAdopted,
            CommandTarget::Harness(live_harness),
        )
        .await
        .expect("connected peer must execute AttachAdopted synchronously");
    assert_eq!(outcome, CommandOutcome::Completed);

    // 3. Remote session/load failure on Replica B -> propagates typed Handshake error.
    fail_handshake.store(true, Ordering::SeqCst);
    let handshake_err = forwarder
        .forward(
            AgentSessionId::TEST_B,
            HarnessCommand::AttachAdopted,
            CommandTarget::Harness(live_harness),
        )
        .await
        .expect_err("remote handshake refusal must propagate");
    assert!(
        matches!(
            handshake_err,
            HarnessError::Handshake(ref msg) if msg == "the runtime did not load the adopted session"
        ),
        "expected Handshake error, got {handshake_err:?}"
    );
    assert_eq!(
        *seen_kinds.lock().unwrap(),
        vec![CommandKind::AttachAdopted, CommandKind::AttachAdopted]
    );

    server_b.shutdown.cancel();
    server_b.tasks.wait().await;
}

#[tokio::test]
async fn redis_command_forwarder_refuses_attach_adopted_instead_of_false_success() {
    let redis = redis::Client::open("redis://127.0.0.1:6379").unwrap();
    let forwarder = RedisCommandForwarder::new(redis);
    let error = forwarder
        .forward(
            AgentSessionId::TEST_A,
            HarnessCommand::AttachAdopted,
            CommandTarget::Harness(HarnessId::TEST_A),
        )
        .await
        .expect_err("Redis pub/sub must refuse AttachAdopted");
    assert!(
        matches!(
            error,
            HarnessError::Session(AgentSessionError::RuntimeUnavailable(_))
        ),
        "expected RuntimeUnavailable, got {error:?}"
    );
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn pg_peer_resolver_filters_stale_draining_and_orders_harness_holders(pool: sqlx::PgPool) {
    let resolver = PgPeerResolver::new(pool.clone());
    let live_a = ReplicaId::mint();
    let live_b = ReplicaId::mint();
    let draining = ReplicaId::mint();
    let stale = ReplicaId::mint();
    let pre_rollout = ReplicaId::mint();

    sqlx::query!(
        r#"
        INSERT INTO harness_replica (id, last_heartbeat_at, address, draining_at)
        VALUES
            ($1, now(), 'https://10.0.1.1:8449', NULL),
            ($2, now(), 'https://10.0.1.2:8449', NULL),
            ($3, now(), 'https://10.0.1.3:8449', now()),
            ($4, now() - interval '120 seconds', 'https://10.0.1.4:8449', NULL),
            ($5, now(), NULL, NULL)
        "#,
        live_a.as_uuid(),
        live_b.as_uuid(),
        draining.as_uuid(),
        stale.as_uuid(),
        pre_rollout.as_uuid(),
    )
    .execute(&pool)
    .await
    .unwrap();

    // resolve_replica returns live replicas (including address=None pre-rollout) and omits draining/stale.
    assert_eq!(
        resolver.resolve_replica(live_a).await.unwrap(),
        Some(ResolvedPeer {
            replica: live_a,
            address: Some(ReplicaAddress::new("https://10.0.1.1:8449")),
        })
    );
    assert_eq!(
        resolver.resolve_replica(pre_rollout).await.unwrap(),
        Some(ResolvedPeer {
            replica: pre_rollout,
            address: None,
        })
    );
    assert_eq!(resolver.resolve_replica(draining).await.unwrap(), None);
    assert_eq!(resolver.resolve_replica(stale).await.unwrap(), None);

    // Insert a harness with older live_a, newer live_b, newer draining, and expired lease.
    let harness = HarnessId::new_from_uuid(macro_uuid::Uuid::new_v4());
    sqlx::query!(
        r#"
        INSERT INTO harnesses (id, name, owner_user_id, created_by)
        VALUES ($1, 'peer-test', 'macro|test@example.com', 'macro|test@example.com')
        "#,
        harness.as_uuid(),
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query!(
        r#"
        INSERT INTO harness_runtime_connection (harness_id, id, replica_id, connected_at, lease_expires_at)
        VALUES
            ($1, $2, $3, now() - interval '10 seconds', now() + interval '60 seconds'),
            ($1, $4, $5, now() - interval '5 seconds', now() + interval '60 seconds'),
            ($1, $6, $7, now(), now() + interval '60 seconds'),
            ($1, $8, $3, now() + interval '1 second', now() - interval '1 second')
        "#,
        harness.as_uuid(),
        macro_uuid::Uuid::new_v4(),
        live_a.as_uuid(),
        macro_uuid::Uuid::new_v4(),
        live_b.as_uuid(),
        macro_uuid::Uuid::new_v4(),
        draining.as_uuid(),
        macro_uuid::Uuid::new_v4(),
    )
    .execute(&pool)
    .await
    .unwrap();

    // Must skip draining replica and expired lease, choosing newest live_b deterministically!
    assert_eq!(
        resolver.resolve_harness(harness).await.unwrap(),
        Some(ResolvedPeer {
            replica: live_b,
            address: Some(ReplicaAddress::new("https://10.0.1.2:8449")),
        })
    );
}
