use pretty_assertions::assert_eq;
use strum::IntoEnumIterator;

use super::{CallerService, Rpc, UnknownCaller};

#[test]
fn a_caller_is_read_from_its_certificate_identity() {
    for (identity, caller) in [
        (
            "spiffe://macro.com/local/email-service",
            CallerService::EmailService,
        ),
        (
            "spiffe://macro.com/dev/agent-harness-service",
            CallerService::AgentHarnessService,
        ),
        (
            "spiffe://macro.com/prd/calendar-service",
            CallerService::CalendarService,
        ),
    ] {
        assert_eq!(CallerService::from_identity(identity).unwrap(), caller);
    }
}

#[test]
fn an_identity_outside_the_trust_domain_or_naming_no_caller_is_refused() {
    for identity in [
        "spiffe://example.com/prd/email-service",
        "spiffe://macro.com/email-service",
        "spiffe://macro.com/prd/search-service",
        "spiffe://macro.com/prod/email-service",
        "spiffe://macro.com/staging/email-service",
        "spiffe://macro.com/development/email-service",
        "email-service",
    ] {
        assert_eq!(
            CallerService::from_identity(identity).unwrap_err(),
            UnknownCaller(identity.to_owned())
        );
    }
}

#[test]
fn every_rpc_has_a_caller_and_only_the_email_service_moves_grants() {
    for rpc in Rpc::iter() {
        assert!(
            [
                CallerService::EmailService,
                CallerService::CalendarService,
                CallerService::DocumentStorageService,
                CallerService::AgentHarnessService,
            ]
            .into_iter()
            .any(|caller| rpc.allows(caller)),
            "{rpc:?} has no caller"
        );
    }
    assert!(Rpc::RelocateInboxGrant.allows(CallerService::EmailService));
    assert!(!Rpc::RelocateInboxGrant.allows(CallerService::AgentHarnessService));
    assert!(!Rpc::Settle.allows(CallerService::EmailService));
    assert!(Rpc::GetMicrosoftAccessToken.allows(CallerService::CalendarService));
    assert!(Rpc::GetGoogleAccessToken.allows(CallerService::CalendarService));
}
