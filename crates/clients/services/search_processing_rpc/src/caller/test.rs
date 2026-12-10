use macro_rpc::server::{CallerPolicy, PeerIdentity};

use super::*;

#[test]
fn slack_import_worker_is_allowed_on_every_backfill_rpc_in_every_environment() {
    let policy = policy();
    for env in ["local", "dev", "prd"] {
        let peer = PeerIdentity::new(format!("spiffe://macro.com/{env}/slack-import-worker"));
        for &rpc in Rpc::ALL {
            assert!(
                policy.authorize(Some(&peer), rpc).is_ok(),
                "{env} slack-import-worker should be allowed on {rpc:?}"
            );
        }
    }
}

#[test]
fn policy_denies_missing_unknown_and_malformed_spiffe_identities() {
    let policy = policy();
    for identity in [
        None,
        Some("spiffe://macro.com/dev/document-storage-service"),
        Some("spiffe://macro.com/dev/authentication-service"),
        Some("spiffe://macro.com/staging/slack-import-worker"),
        Some("spiffe://macro.com/dev/slack-import-worker/extra"),
        Some("spiffe://other.example/dev/slack-import-worker"),
        Some("not-a-spiffe-uri"),
    ] {
        let peer = identity.map(|id| PeerIdentity::new(id.to_owned()));
        for &rpc in Rpc::ALL {
            let status = policy
                .authorize(peer.as_ref(), rpc)
                .expect_err("disallowed peer must be rejected");
            assert_eq!(status.code(), tonic::Code::PermissionDenied);
            assert!(
                status.details().is_empty(),
                "denial must be bare PERMISSION_DENIED with no ErrorInfo details"
            );
        }
    }
}

#[test]
fn every_rpc_allows_at_least_one_caller() {
    for &rpc in Rpc::ALL {
        assert!(
            CallerService::ALL.iter().any(|&caller| allows(rpc, caller)),
            "{rpc:?} has no allowed caller"
        );
    }
}
