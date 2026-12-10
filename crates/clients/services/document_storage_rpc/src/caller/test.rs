use macro_rpc::server::{CallerPolicy as _, PeerIdentity};
use tonic::Code;

use super::{CallerService, Rpc, allows, policy};

#[test]
fn cleanup_rpcs_allow_only_authentication_service() {
    let cleanup_rpcs = [
        Rpc::CleanupDeleteUserItems,
        Rpc::CleanupPurgeOwnedEntity,
        Rpc::CleanupDeleteTeamPasswords,
        Rpc::CleanupInitializeStarterDocs,
    ];
    for rpc in cleanup_rpcs {
        assert!(allows(rpc, CallerService::AuthenticationService));
        assert!(!allows(rpc, CallerService::AgentHarnessService));
    }
}

#[test]
fn search_rpcs_allow_only_agent_harness_service() {
    let search_rpcs = [Rpc::SearchSearchUnified, Rpc::SearchSearchChannelNames];
    for rpc in search_rpcs {
        assert!(allows(rpc, CallerService::AgentHarnessService));
        assert!(!allows(rpc, CallerService::AuthenticationService));
    }
}

#[test]
fn policy_enforces_spiffe_identities_for_every_rpc() {
    let policy = policy();
    let auth_peer = PeerIdentity::new("spiffe://macro.com/prd/authentication-service");
    let harness_peer = PeerIdentity::new("spiffe://macro.com/prd/agent-harness-service");
    let unknown_peer = PeerIdentity::new("spiffe://macro.com/prd/email-service");

    for &rpc in Rpc::ALL {
        let missing = policy
            .authorize(None, rpc)
            .expect_err("missing peer must be denied");
        assert_eq!(missing.code(), Code::PermissionDenied);
        assert!(missing.details().is_empty());

        let unknown = policy
            .authorize(Some(&unknown_peer), rpc)
            .expect_err("unknown peer must be denied");
        assert_eq!(unknown.code(), Code::PermissionDenied);
        assert!(unknown.details().is_empty());

        let (allowed_peer, denied_peer) = match rpc {
            Rpc::CleanupDeleteUserItems
            | Rpc::CleanupPurgeOwnedEntity
            | Rpc::CleanupDeleteTeamPasswords
            | Rpc::CleanupInitializeStarterDocs => (&auth_peer, &harness_peer),
            Rpc::SearchSearchUnified | Rpc::SearchSearchChannelNames => (&harness_peer, &auth_peer),
        };
        policy
            .authorize(Some(allowed_peer), rpc)
            .expect("allowed peer must pass");
        let denied = policy
            .authorize(Some(denied_peer), rpc)
            .expect_err("wrong service must be denied");
        assert_eq!(denied.code(), Code::PermissionDenied);
        assert!(denied.details().is_empty());
    }
}
