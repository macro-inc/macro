use std::time::Duration;

use agent_client_protocol::schema::v1::SessionId;
use agent_fold_core::model::Harness as FoldHarness;
use agent_runtime_protocol_core::action::AgentAction;
use agent_session_core::error::AgentSessionError;
use agent_session_core::model::AgentSessionId;
use opentelemetry::metrics::MeterProvider as _;
use opentelemetry_sdk::metrics::{InMemoryMetricExporter, SdkMeterProvider};

use super::*;
use crate::error::HarnessError;
use crate::model::AgentKind;

#[test]
fn client_version_sanitizes_headers_and_rejects_pii_or_arbitrary_strings() {
    assert_eq!(
        ClientVersion::parse("2026.12.1").map(|v| v.as_str().to_owned()),
        Some("2026.12.1".to_owned())
    );
    assert_eq!(
        ClientVersion::parse("2026.12").map(|v| v.as_str().to_owned()),
        Some("2026.12".to_owned())
    );
    assert_eq!(
        ClientVersion::parse("v0.4.2-RC.1+abcdef123456").map(|v| v.as_str().to_owned()),
        Some("0.4.2-rc.1".to_owned())
    );
    assert_eq!(
        ClientVersion::parse("V1.2.3-beta").map(|v| v.as_str().to_owned()),
        Some("1.2.3-beta".to_owned())
    );
    assert_eq!(
        ClientVersion::parse("macrod/2026.12.1 (linux x86_64)").map(|v| v.as_str().to_owned()),
        Some("2026.12.1".to_owned())
    );
    assert_eq!(
        ClientVersion::parse_user_agent("macrod/v1.2.3 tokio-tungstenite/0.24")
            .map(|v| v.as_str().to_owned()),
        Some("1.2.3".to_owned())
    );

    // Non-macrod UAs, SSNs, phone numbers, usernames/hostnames, git hashes,
    // emails, paths, URLs, and oversized values are all rejected.
    for rejected in [
        "",
        "   ",
        "123-45-6789",
        "1-800-555-0199",
        "0_user_host",
        "0.1.0-g1234abcd",
        "0.1.0-dev.20261211",
        "0.1.0-rc.1234",
        "1",
        "1.2.3.4",
        "12345.0.0",
        "0deadbeefcafebabe",
        "Mozilla/5.0 (Macintosh; Intel Mac OS X)",
        "user@example.com",
        "macrod/user@example.com",
        "https://example.com/1.0",
        "/home/person/macrod",
        "v1.2.3/extra",
        "v1234567890123456789012345678901234567890",
    ] {
        assert_eq!(ClientVersion::parse(rejected), None, "parse({rejected:?})");
        assert_eq!(
            ClientVersion::parse_user_agent(rejected),
            None,
            "parse_user_agent({rejected:?})"
        );
    }

    // Header takes precedence over User-Agent; invalid header falls back to valid UA.
    assert_eq!(
        ClientVersion::from_headers(Some("2026.12.2"), Some("macrod/2026.12.1")).as_str(),
        "2026.12.2"
    );
    assert_eq!(
        ClientVersion::from_headers(Some("123-45-6789"), Some("macrod/v2026.12.1")).as_str(),
        "2026.12.1"
    );
    assert_eq!(
        ClientVersion::from_headers(None, Some("Mozilla/5.0")).as_str(),
        "unknown"
    );
}

#[test]
fn session_bridge_kind_distinguishes_adopted_primary_and_managed() {
    let adopted = SessionId::from("adopted:0190f0f0-0000-7000-8000-000000000001");
    let primary = SessionId::from("ses_12345");

    assert_eq!(
        SessionBridgeKind::for_session(AgentKind::External, Some(&adopted)),
        SessionBridgeKind::Adopted
    );
    assert_eq!(
        SessionBridgeKind::for_session(AgentKind::External, Some(&primary)),
        SessionBridgeKind::Primary
    );
    assert_eq!(
        SessionBridgeKind::for_session(AgentKind::External, None),
        SessionBridgeKind::Primary
    );
    for managed in [
        AgentKind::InMemory,
        AgentKind::SandboxedCoder,
        AgentKind::Cursor,
        AgentKind::CodexCloud,
    ] {
        assert_eq!(
            SessionBridgeKind::for_session(managed, Some(&adopted)),
            SessionBridgeKind::Managed
        );
    }
}

#[test]
fn harness_variant_maps_slugs_and_fold_harnesses_into_bounded_set() {
    assert_eq!(HarnessVariant::from_slug("macrod"), HarnessVariant::Macrod);
    assert_eq!(
        HarnessVariant::from_slug("macrod-herdr"),
        HarnessVariant::Macrod
    );
    assert_eq!(
        HarnessVariant::from_slug("macrod-herdr-claude"),
        HarnessVariant::ClaudeCode
    );
    assert_eq!(
        HarnessVariant::from_slug("macrod-herdr-codex"),
        HarnessVariant::Codex
    );
    assert_eq!(
        HarnessVariant::from_slug("macro-inmem"),
        HarnessVariant::MacroInmem
    );
    assert_eq!(
        HarnessVariant::from_slug("in-memory"),
        HarnessVariant::MacroInmem
    );
    assert_eq!(
        HarnessVariant::from_slug("codex-cloud"),
        HarnessVariant::CodexCloud
    );
    assert_eq!(HarnessVariant::from_slug(""), HarnessVariant::Unknown);
    assert_eq!(
        HarnessVariant::from_slug("custom-internal-slug"),
        HarnessVariant::Other
    );

    assert_eq!(
        HarnessVariant::from_fold_harness(FoldHarness::Macrod),
        HarnessVariant::Macrod
    );
    assert_eq!(
        HarnessVariant::from_fold_harness(FoldHarness::ClaudeCode),
        HarnessVariant::ClaudeCode
    );
}

#[test]
fn error_category_and_action_kind_classify_without_payloads() {
    let session = AgentSessionId::new();
    assert_eq!(
        ErrorCategory::from_harness_error(&HarnessError::Disconnected(session)),
        ErrorCategory::Disconnected
    );
    assert_eq!(
        ErrorCategory::from_harness_error(&HarnessError::NotOwner(session)),
        ErrorCategory::NotOwner
    );
    assert_eq!(
        ErrorCategory::from_harness_error(&HarnessError::Handshake("secret detail".to_owned())),
        ErrorCategory::Handshake
    );
    assert_eq!(
        ErrorCategory::from_harness_error(&HarnessError::Session(
            AgentSessionError::DeliveryTimedOut(session)
        )),
        ErrorCategory::Timeout
    );
    assert_eq!(
        ErrorCategory::from_agent_session_error(&AgentSessionError::LogTimedOut(session)),
        ErrorCategory::Timeout
    );
    assert_eq!(
        ErrorCategory::from_agent_session_error(&AgentSessionError::FencedOut(session)),
        ErrorCategory::NotOwner
    );
    assert_eq!(
        ErrorCategory::from_agent_session_error(&AgentSessionError::TeamAgentComputer),
        ErrorCategory::Forbidden
    );
    assert_eq!(
        ErrorCategory::from_agent_session_error(&AgentSessionError::NoRuntimeAccess(
            "denied".to_owned()
        )),
        ErrorCategory::Forbidden
    );
    assert_eq!(
        ErrorCategory::from_agent_session_error(&AgentSessionError::ResumeUnsupported(session)),
        ErrorCategory::Runtime
    );
    assert_eq!(
        RuntimeRpcOutcome::from_error_category(ErrorCategory::None),
        RuntimeRpcOutcome::Ok
    );
    assert_eq!(
        RuntimeRpcOutcome::from_error_category(ErrorCategory::Timeout),
        RuntimeRpcOutcome::Timeout
    );
    assert_eq!(
        RuntimeRpcOutcome::from_error_category(ErrorCategory::Disconnected),
        RuntimeRpcOutcome::Error
    );
    assert_eq!(
        ErrorCategory::from_harness_error(&HarnessError::Session(AgentSessionError::Draining(
            session
        ))),
        ErrorCategory::Draining
    );

    assert_eq!(
        ActionKind::of(&AgentAction::prompt("sensitive user prompt")),
        ActionKind::Prompt
    );
    assert_eq!(ActionKind::of(&AgentAction::Stop), ActionKind::Stop);
    assert_eq!(ActionKind::of(&AgentAction::Compact), ActionKind::Compact);
}

#[test]
fn harness_metrics_records_connect_disconnect_session_and_rpc_instruments() {
    let exporter = InMemoryMetricExporter::default();
    let provider = SdkMeterProvider::builder()
        .with_periodic_exporter(exporter.clone())
        .build();
    let meter = provider.meter(METER_NAME);
    let metrics = HarnessMetrics::new(&meter);

    metrics.record_runtime_connect(TransportKind::Ws, DialOutcome::Accepted);
    metrics.record_runtime_disconnect(
        TransportKind::Ws,
        DisconnectReason::TransportClosed,
        HarnessVariant::Macrod,
        Duration::from_secs(12),
    );
    metrics.record_session_event(
        SessionEventKind::ActionDelivered,
        HarnessVariant::ClaudeCode,
        TransportKind::Ws,
        SessionBridgeKind::Adopted,
        RuntimeRpcOutcome::Ok,
        ErrorCategory::None,
    );
    metrics.record_runtime_rpc(
        RuntimeRpcOperation::ListSessions,
        TransportKind::Ws,
        RuntimeRpcOutcome::Timeout,
        ErrorCategory::Timeout,
        Duration::from_millis(500),
    );
    metrics.record_runtime_rpc(
        RuntimeRpcOperation::ForwardCommandClient,
        TransportKind::Grpc,
        RuntimeRpcOutcome::Ok,
        ErrorCategory::None,
        Duration::from_millis(12),
    );
    metrics.record_runtime_rpc(
        RuntimeRpcOperation::ForwardCommandServer,
        TransportKind::Grpc,
        RuntimeRpcOutcome::Ok,
        ErrorCategory::None,
        Duration::from_millis(5),
    );

    provider.force_flush().expect("flush metrics");
    let finished = exporter.get_finished_metrics().expect("read metrics");
    let metric_names: Vec<String> = finished
        .iter()
        .flat_map(|rm| rm.scope_metrics())
        .flat_map(|sm| sm.metrics())
        .map(|m| m.name().to_owned())
        .collect();

    for expected in [
        "agent.harness.runtime.connections",
        "agent.harness.runtime.disconnects",
        "agent.harness.runtime.connection.duration",
        "agent.harness.session.events",
        "agent.harness.runtime.rpc.calls",
        "agent.harness.runtime.rpc.duration",
    ] {
        assert!(
            metric_names.iter().any(|name| name == expected),
            "expected metric {expected} in {metric_names:?}"
        );
    }
}
