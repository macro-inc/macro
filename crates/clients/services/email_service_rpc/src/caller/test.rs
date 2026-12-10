use macro_rpc::server::{CallerPolicy as _, PeerIdentity};
use pretty_assertions::assert_eq;
use tonic::Code;

use super::{CallerService, Rpc, allows, policy};

#[test]
fn every_rpc_has_a_caller_and_only_the_named_ones_are_allowed() {
    for &rpc in Rpc::ALL {
        assert!(
            CallerService::ALL.iter().any(|&caller| allows(rpc, caller)),
            "{rpc:?} has no caller"
        );
    }

    let allowed = |rpc: Rpc| -> Vec<CallerService> {
        CallerService::ALL
            .iter()
            .copied()
            .filter(|&caller| allows(rpc, caller))
            .collect()
    };

    assert_eq!(
        allowed(Rpc::RecentMailListRecentMessages),
        vec![CallerService::AgentHarnessService]
    );
    for rpc in [
        Rpc::AgentMailboxesGetMailbox,
        Rpc::AgentMailboxesListMessages,
        Rpc::AgentMailboxesGetMessage,
        Rpc::AgentMailboxesListIndexed,
        Rpc::AgentMailboxesGetIndexed,
    ] {
        assert_eq!(
            allowed(rpc),
            vec![
                CallerService::AuthenticationService,
                CallerService::DocumentStorageService,
                CallerService::AgentHarnessService,
            ]
        );
    }
    assert_eq!(
        allowed(Rpc::AgentMailboxesProvision),
        vec![CallerService::AuthenticationService]
    );
    assert_eq!(
        allowed(Rpc::AgentMailboxesRelease),
        vec![CallerService::AuthenticationService]
    );
    assert_eq!(
        allowed(Rpc::MailAdminRun),
        vec![CallerService::AgentHarnessService]
    );
    assert_eq!(
        allowed(Rpc::DraftRepliesDraftAhead),
        vec![CallerService::EmailService]
    );
}

#[test]
fn policy_enforces_spiffe_identities_for_every_rpc() {
    let policy = policy();
    let unknown_peers = [
        PeerIdentity::new("spiffe://example.com/prd/agent-harness-service"),
        PeerIdentity::new("spiffe://macro.com/agent-harness-service"),
        PeerIdentity::new("spiffe://macro.com/prd/calendar-service"),
        PeerIdentity::new("agent-harness-service"),
    ];

    for &rpc in Rpc::ALL {
        let missing = policy
            .authorize(None, rpc)
            .expect_err("missing peer must be denied");
        assert_eq!(missing.code(), Code::PermissionDenied);
        assert!(missing.details().is_empty());

        for unknown in &unknown_peers {
            let denied = policy
                .authorize(Some(unknown), rpc)
                .expect_err("unknown peer must be denied");
            assert_eq!(denied.code(), Code::PermissionDenied);
            assert!(denied.details().is_empty());
        }

        for &caller in CallerService::ALL {
            let service: &'static str = caller.into();
            let peer = PeerIdentity::new(format!("spiffe://macro.com/prd/{service}"));
            if allows(rpc, caller) {
                policy
                    .authorize(Some(&peer), rpc)
                    .expect("allowed peer must pass");
            } else {
                let denied = policy
                    .authorize(Some(&peer), rpc)
                    .expect_err("disallowed peer must be denied");
                assert_eq!(denied.code(), Code::PermissionDenied);
                assert!(denied.details().is_empty());
            }
        }
    }
}
