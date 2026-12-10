use macro_rpc::server::{CallerPolicy, PeerIdentity};
use tonic::Code;

use super::{CallerService, Rpc, allows, policy};

#[test]
fn policy_accepts_known_callers_across_environments() {
    let policy = policy();
    for env in ["local", "dev", "prd"] {
        for &caller in CallerService::ALL {
            let service: &'static str = caller.into();
            let peer = PeerIdentity::new(format!("spiffe://macro.com/{env}/{service}"));
            for &rpc in Rpc::ALL {
                let result = policy.authorize(Some(&peer), rpc);
                if allows(rpc, caller) {
                    assert!(result.is_ok(), "{service} should be allowed on {rpc:?}");
                } else {
                    let status = result.expect_err("disallowed caller must be refused");
                    assert_eq!(status.code(), Code::PermissionDenied);
                }
            }
        }
    }
}

#[test]
fn policy_rejects_missing_and_unknown_identities() {
    let policy = policy();
    let bad_identities = [
        "",
        "https://macro.com/prd/email-service",
        "spiffe://other.com/prd/email-service",
        "spiffe://macro.com/staging/email-service",
        "spiffe://macro.com/prd/unknown-service",
        "spiffe://macro.com/prd/email-service/extra",
        "spiffe://macro.com/prd/email-service/",
    ];
    for &rpc in Rpc::ALL {
        assert_eq!(
            policy.authorize(None, rpc).unwrap_err().code(),
            Code::PermissionDenied
        );
        for raw in bad_identities {
            let peer = PeerIdentity::new(raw);
            assert_eq!(
                policy.authorize(Some(&peer), rpc).unwrap_err().code(),
                Code::PermissionDenied,
                "identity {raw:?} must be denied on {rpc:?}"
            );
        }
    }
}
