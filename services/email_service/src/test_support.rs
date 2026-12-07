//! What the crate's tests share.

use authentication_service_rpc::client::{AuthRpcClient, InternalRpcCredentials};

/// The repository's local development certificate and key. Not a secret:
/// see `infra/local/certs/README.md`.
const CERTIFICATE: &str = include_str!("../../../infra/local/certs/localhost.pem");
const KEY: &str = include_str!("../../../infra/local/certs/localhost-key.pem");

/// An authentication service client for tests whose tokens come from the
/// Redis cache: nothing listens where it points, and it connects only when
/// called.
pub(crate) fn unreachable_auth_client() -> AuthRpcClient {
    AuthRpcClient::connect(
        &"https://127.0.0.1:9",
        &"spiffe://macro.com/local/authentication-service",
        &InternalRpcCredentials {
            certificate_pem: CERTIFICATE.to_owned(),
            private_key_pem: KEY.to_owned().into(),
            ca_bundle_pem: CERTIFICATE.to_owned(),
        },
    )
    .expect("the local development certificate makes a client")
}
