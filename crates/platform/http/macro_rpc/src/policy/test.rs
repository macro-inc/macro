use std::sync::Arc;

use pretty_assertions::assert_eq;
use tonic::Code;
use tonic_types::StatusExt;

use super::{
    AllowAll, CallerPolicy, InvalidSpiffeIdentity, PinnedPeerPolicy, RpcMethod, SpiffeEnvironment,
    SpiffeIdentity, SpiffePolicy, UnknownCaller, authorize_spiffe, parse_caller,
};
use crate::client::Method;
use crate::server::PeerIdentity;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TestRpc {
    GetToken,
    Settle,
}

impl RpcMethod for TestRpc {
    fn method(self) -> Method {
        match self {
            Self::GetToken => Method {
                service: "test.v1.Tokens",
                method: "GetToken",
            },
            Self::Settle => Method {
                service: "test.v1.Billing",
                method: "Settle",
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
enum TestCaller {
    EmailService,
    AgentHarnessService,
}

fn allows(rpc: TestRpc, caller: TestCaller) -> bool {
    match rpc {
        TestRpc::GetToken => matches!(
            caller,
            TestCaller::EmailService | TestCaller::AgentHarnessService
        ),
        TestRpc::Settle => matches!(caller, TestCaller::AgentHarnessService),
    }
}

#[test]
fn spiffe_identity_parses_local_dev_and_prd() {
    for (raw, expected_env, expected_service) in [
        (
            "spiffe://macro.com/local/email-service",
            SpiffeEnvironment::Local,
            "email-service",
        ),
        (
            "spiffe://macro.com/dev/authentication-service",
            SpiffeEnvironment::Dev,
            "authentication-service",
        ),
        (
            "spiffe://macro.com/prd/agent-harness-v2",
            SpiffeEnvironment::Prd,
            "agent-harness-v2",
        ),
    ] {
        let parsed = SpiffeIdentity::parse(raw).unwrap();
        assert_eq!(parsed.environment, expected_env);
        assert_eq!(parsed.service, expected_service);
        assert_eq!(parsed.to_string(), raw);
    }
}

#[test]
fn spiffe_identity_rejects_malformed_or_unexpected_inputs() {
    let invalid = [
        "",
        "email-service",
        "macro.com/prd/email-service",
        "https://macro.com/prd/email-service",
        "SPIFFE://macro.com/prd/email-service",
        "spiffe://other.com/prd/email-service",
        "spiffe://macro.com.evil/prd/email-service",
        "spiffe://macro.com/staging/email-service",
        "spiffe://macro.com/PRD/email-service",
        "spiffe://macro.com/prd/",
        "spiffe://macro.com/prd",
        "spiffe://macro.com/prd/email-service/",
        "spiffe://macro.com/prd/email-service/extra",
        "spiffe://macro.com/prd/-",
        "spiffe://macro.com/prd/--",
        "spiffe://macro.com/prd/-foo",
        "spiffe://macro.com/prd/foo-",
        "spiffe://macro.com/prd/foo--bar",
        "spiffe://macro.com/prd/Email-Service",
        "spiffe://macro.com/prd/EMAIL",
        "spiffe://macro.com/prd/email_service",
        "spiffe://macro.com/prd/email service",
        " spiffe://macro.com/prd/email-service",
        "spiffe://macro.com/prd/email-service ",
        "spiffe://macro.com/prd/email-service\n",
    ];

    for raw in invalid {
        assert_eq!(
            SpiffeIdentity::parse(raw),
            Err(InvalidSpiffeIdentity(raw.to_owned())),
            "expected {raw:?} to be rejected"
        );
    }
}

#[test]
fn parse_caller_maps_valid_identities_and_rejects_unknown_ones() {
    assert_eq!(
        parse_caller::<TestCaller>("spiffe://macro.com/prd/email-service"),
        Ok(TestCaller::EmailService)
    );
    assert_eq!(
        parse_caller::<TestCaller>("spiffe://macro.com/local/agent-harness-service"),
        Ok(TestCaller::AgentHarnessService)
    );
    assert_eq!(
        parse_caller::<TestCaller>("spiffe://macro.com/prd/calendar-service"),
        Err(UnknownCaller(
            "spiffe://macro.com/prd/calendar-service".to_owned()
        ))
    );
    assert_eq!(
        parse_caller::<TestCaller>("spiffe://other.com/prd/email-service"),
        Err(UnknownCaller(
            "spiffe://other.com/prd/email-service".to_owned()
        ))
    );
}

#[test]
fn authorize_spiffe_rejects_missing_unknown_and_disallowed_peers_with_bare_permission_denied() {
    let missing = authorize_spiffe::<_, TestCaller>(None, TestRpc::GetToken, allows).unwrap_err();
    assert_eq!(missing.code(), Code::PermissionDenied);
    assert!(missing.get_details_error_info().is_none());

    let stranger = PeerIdentity::new("spiffe://macro.com/prd/calendar-service");
    let unknown =
        authorize_spiffe::<_, TestCaller>(Some(&stranger), TestRpc::GetToken, allows).unwrap_err();
    assert_eq!(unknown.code(), Code::PermissionDenied);
    assert!(unknown.get_details_error_info().is_none());

    let malformed = PeerIdentity::new("spiffe://other.com/prd/email-service");
    let bad_domain =
        authorize_spiffe::<_, TestCaller>(Some(&malformed), TestRpc::GetToken, allows).unwrap_err();
    assert_eq!(bad_domain.code(), Code::PermissionDenied);
    assert!(bad_domain.get_details_error_info().is_none());

    let email = PeerIdentity::new("spiffe://macro.com/prd/email-service");
    let disallowed =
        authorize_spiffe::<_, TestCaller>(Some(&email), TestRpc::Settle, allows).unwrap_err();
    assert_eq!(disallowed.code(), Code::PermissionDenied);
    assert!(disallowed.get_details_error_info().is_none());
    assert!(disallowed.message().contains("test.v1.Billing/Settle"));
    assert!(disallowed.message().contains("email-service"));

    assert!(authorize_spiffe::<_, TestCaller>(Some(&email), TestRpc::GetToken, allows).is_ok());
}

#[test]
fn spiffe_policy_implements_caller_policy_and_is_copy_and_arc_shareable() {
    let policy = SpiffePolicy::new(allows);
    let copied = policy;
    let shared = Arc::new(SpiffePolicy::new(|rpc: TestRpc, caller: TestCaller| {
        allows(rpc, caller)
    }));

    let harness = PeerIdentity::new("spiffe://macro.com/dev/agent-harness-service");
    let email = PeerIdentity::new("spiffe://macro.com/dev/email-service");

    assert!(copied.authorize(Some(&harness), TestRpc::Settle).is_ok());
    assert_eq!(
        policy
            .authorize(Some(&email), TestRpc::Settle)
            .unwrap_err()
            .code(),
        Code::PermissionDenied
    );
    assert!(shared.authorize(Some(&email), TestRpc::GetToken).is_ok());
    assert_eq!(
        shared
            .authorize(None, TestRpc::GetToken)
            .unwrap_err()
            .code(),
        Code::PermissionDenied
    );
}

#[test]
fn pinned_peer_and_test_allow_all_policies_permit_calls() {
    let pinned = PinnedPeerPolicy::trust_pinned_mtls_client();
    assert!(pinned.authorize(None, TestRpc::GetToken).is_ok());

    assert!(AllowAll.authorize(None, TestRpc::Settle).is_ok());
}
