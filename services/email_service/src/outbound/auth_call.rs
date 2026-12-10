use authentication_service_rpc::AuthRpcError;
use authentication_service_rpc::api::Empty;

/// A call to the authentication service that failed, or that was never made
/// because an argument it needs was empty.
#[derive(Debug, thiserror::Error)]
pub enum AuthCallError {
    /// An argument the call needs was empty.
    #[error(transparent)]
    Invalid(#[from] Empty),
    /// The call failed.
    #[error(transparent)]
    Rpc(#[from] AuthRpcError),
}
