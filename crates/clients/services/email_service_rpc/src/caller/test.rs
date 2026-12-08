use pretty_assertions::assert_eq;
use strum::IntoEnumIterator;

use super::{CallerService, Rpc, UnknownCaller};

#[test]
fn a_caller_is_read_from_its_certificate_identity() {
    for (identity, caller) in [
        (
            "spiffe://macro.com/local/document-storage-service",
            CallerService::DocumentStorageService,
        ),
        (
            "spiffe://macro.com/dev/email-service",
            CallerService::EmailService,
        ),
        (
            "spiffe://macro.com/prd/authentication-service",
            CallerService::AuthenticationService,
        ),
    ] {
        assert_eq!(CallerService::from_identity(identity).unwrap(), caller);
    }
}

#[test]
fn an_identity_outside_the_trust_domain_or_naming_no_caller_is_refused() {
    for identity in [
        "spiffe://example.com/prd/agent-harness-service",
        "spiffe://macro.com/agent-harness-service",
        "spiffe://macro.com/prd/calendar-service",
        "spiffe://macro.com/prod/agent-harness-service",
        "spiffe://macro.com/staging/agent-harness-service",
        "spiffe://macro.com/development/agent-harness-service",
        "spiffe://macro.com/prd/agent-harness-service/extra",
        "spiffe://macro.com/prd/agent-harness-service/",
        "agent-harness-service",
    ] {
        assert_eq!(
            CallerService::from_identity(identity).unwrap_err(),
            UnknownCaller(identity.to_owned())
        );
    }
}

#[test]
fn every_rpc_has_a_caller_and_only_the_named_ones_change_anything() {
    let callers = [
        CallerService::EmailService,
        CallerService::AuthenticationService,
        CallerService::DocumentStorageService,
        CallerService::AgentHarnessService,
    ];
    for rpc in Rpc::iter() {
        assert!(
            callers.into_iter().any(|caller| rpc.allows(caller)),
            "{rpc:?} has no caller"
        );
    }
    let allowed = |rpc: Rpc| -> Vec<CallerService> {
        callers
            .into_iter()
            .filter(|caller| rpc.allows(*caller))
            .collect()
    };
    assert_eq!(
        allowed(Rpc::Release),
        vec![CallerService::AuthenticationService]
    );
    assert_eq!(
        allowed(Rpc::Provision),
        vec![CallerService::AuthenticationService]
    );
    assert_eq!(
        allowed(Rpc::RunMailCommand),
        vec![CallerService::AgentHarnessService]
    );
    assert_eq!(allowed(Rpc::DraftAhead), vec![CallerService::EmailService]);
    assert!(!Rpc::GetMessage.allows(CallerService::EmailService));
}
