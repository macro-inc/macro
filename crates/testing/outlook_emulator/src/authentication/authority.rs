//! The identities the stand-in and its callers present under a throwaway
//! internal CA (`macro_rpc::test_support::InternalRpcAuthority`), so the
//! stand-in is served as the real authentication service is: CA-signed mTLS,
//! each leaf naming its service, every call authorized by the caller's
//! identity. Generated per run; nothing is written to disk or committed.

use authentication_service_rpc::caller::CallerService;
use authentication_service_rpc::client::InternalRpcCredentials;
pub use macro_rpc::test_support::InternalRpcAuthority;

/// The identity the stand-in presents: the authentication service's in
/// the `local` environment (`AuthServiceRpcIdentity`'s local value), so
/// callers need no identity override.
pub const STAND_IN_IDENTITY: &str = "spiffe://macro.com/local/authentication-service";

/// The `local` identity of a service that calls the authentication service.
pub fn caller_identity(caller: CallerService) -> String {
    format!("spiffe://macro.com/local/{}", <&str>::from(caller))
}

/// The stand-in's own credentials under `authority`.
pub fn stand_in(authority: &InternalRpcAuthority) -> Result<InternalRpcCredentials, rcgen::Error> {
    authority.issue(STAND_IN_IDENTITY)
}

/// `caller`'s credentials under `authority`.
pub fn caller(
    authority: &InternalRpcAuthority,
    caller: CallerService,
) -> Result<InternalRpcCredentials, rcgen::Error> {
    authority.issue(&caller_identity(caller))
}
