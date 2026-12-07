use pretty_assertions::assert_eq;
use strum::IntoEnumIterator;

use super::{CallerService, Rpc, UnknownCaller};

#[test]
fn a_caller_is_read_from_its_certificate_identity() {
    for environment in ["local", "dev", "prd"] {
        assert_eq!(
            CallerService::from_identity(&format!(
                "spiffe://macro.com/{environment}/authentication-service"
            ))
            .unwrap(),
            CallerService::AuthenticationService
        );
    }
}

#[test]
fn an_identity_outside_the_trust_domain_or_naming_no_caller_is_refused() {
    for identity in [
        "spiffe://example.com/prd/authentication-service",
        "spiffe://macro.com/authentication-service",
        "spiffe://macro.com/prd/agent-harness-service",
        "spiffe://macro.com/prd/search-service",
        "spiffe://macro.com/prd/authentication-service/extra",
        "authentication-service",
        "",
    ] {
        assert_eq!(
            CallerService::from_identity(identity).unwrap_err(),
            UnknownCaller(identity.to_owned())
        );
    }
}

#[test]
fn every_rpc_has_a_caller() {
    for rpc in Rpc::iter() {
        assert!(
            rpc.allows(CallerService::AuthenticationService),
            "{rpc:?} has no caller"
        );
    }
}
