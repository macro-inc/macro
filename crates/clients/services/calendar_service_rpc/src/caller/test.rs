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
            "spiffe://macro.com/dev/document-storage-service",
            CallerService::DocumentStorageService,
        ),
        (
            "spiffe://macro.com/prd/document-storage-service",
            CallerService::DocumentStorageService,
        ),
        (
            "spiffe://macro.com/local/agent-harness-service",
            CallerService::AgentHarnessService,
        ),
        (
            "spiffe://macro.com/dev/agent-harness-service",
            CallerService::AgentHarnessService,
        ),
        (
            "spiffe://macro.com/prd/agent-harness-service",
            CallerService::AgentHarnessService,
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
        "spiffe://macro.com/prd/email-service",
        "spiffe://macro.com/prd/authentication-service",
        "spiffe://macro.com/prd/static-file-service",
        "spiffe://macro.com/prd/connection-gateway",
        "spiffe://macro.com/prod/agent-harness-service",
        "spiffe://macro.com/staging/agent-harness-service",
        "spiffe://macro.com/development/document-storage-service",
        "spiffe://macro.com/prd/agent-harness-service/extra",
        "spiffe://macro.com/prd/agent-harness-service/",
        "agent-harness-service",
        "",
    ] {
        assert_eq!(
            CallerService::from_identity(identity).unwrap_err(),
            UnknownCaller(identity.to_owned())
        );
    }
}

#[test]
fn every_rpc_allows_only_document_storage_and_agent_harness() {
    let callers = [
        CallerService::DocumentStorageService,
        CallerService::AgentHarnessService,
    ];
    for rpc in Rpc::iter() {
        let allowed: Vec<CallerService> = callers
            .into_iter()
            .filter(|caller| rpc.allows(*caller))
            .collect();
        assert_eq!(
            allowed,
            callers.to_vec(),
            "unexpected allowlist for {rpc:?}"
        );
    }
}
