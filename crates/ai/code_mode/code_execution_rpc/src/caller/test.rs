use macro_rpc::server::{CallerPolicy as _, PeerIdentity};
use pretty_assertions::assert_eq;
use tonic::Code;

use super::{CallerService, Rpc, allows, policy};

#[test]
fn only_the_harness_may_run_or_check() {
    for &rpc in Rpc::ALL {
        let allowed: Vec<_> = CallerService::ALL
            .iter()
            .copied()
            .filter(|&caller| allows(rpc, caller))
            .collect();
        assert_eq!(allowed, vec![CallerService::AgentHarnessService], "{rpc:?}");
    }
}

#[test]
fn the_policy_admits_the_harness_and_denies_everyone_else() {
    let policy = policy();
    let harness = ["local", "dev", "prd"]
        .map(|env| PeerIdentity::new(format!("spiffe://macro.com/{env}/agent-harness-service")));
    let others = [
        PeerIdentity::new("spiffe://macro.com/prd/email-service"),
        PeerIdentity::new("spiffe://macro.com/prd/code-execution-service"),
        PeerIdentity::new("spiffe://macro.com/prd/document-storage-service"),
        PeerIdentity::new("spiffe://example.com/prd/agent-harness-service"),
        PeerIdentity::new("spiffe://macro.com/agent-harness-service"),
        PeerIdentity::new("agent-harness-service"),
    ];
    for &rpc in Rpc::ALL {
        for peer in &harness {
            policy
                .authorize(Some(peer), rpc)
                .expect("the harness is allowed");
        }
        for peer in others.iter().map(Some).chain([None]) {
            let denied = policy
                .authorize(peer, rpc)
                .expect_err("anyone else is denied");
            assert_eq!(denied.code(), Code::PermissionDenied, "{peer:?} {rpc:?}");
            assert!(denied.details().is_empty());
        }
    }
}
