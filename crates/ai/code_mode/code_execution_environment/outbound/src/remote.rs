//! The code execution service as an [`ExecutionEnvironment`]: its gRPC
//! client (`code_execution_rpc`) at the environment's service URL, checking
//! the service's certificate names its identity.

use std::sync::Arc;

use code_execution_environment_core::ExecutionEnvironment;
use service_urls::{CodeExecutionServiceRpcIdentity, CodeExecutionServiceRpcUrl};

pub use code_execution_rpc::client::InternalRpcCredentials;

/// How a host reaches the code execution service.
pub struct RemoteSettings {
    /// The host's own internal mTLS leaf, which the service's caller policy
    /// reads its identity from.
    pub credentials: InternalRpcCredentials,
    /// Connections used in turn, so a load balancer spreads one host's runs
    /// over the service's hosts. At least one.
    pub channels: usize,
}

impl std::fmt::Debug for RemoteSettings {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RemoteSettings")
            .field("channels", &self.channels)
            .finish_non_exhaustive()
    }
}

/// The service at `CodeExecutionServiceRpcUrl`, presenting a certificate
/// that names `CodeExecutionServiceRpcIdentity`. Makes no request.
pub fn connect(
    settings: RemoteSettings,
) -> Result<Arc<dyn ExecutionEnvironment>, rootcause::Report> {
    let environment = code_execution_rpc::client::RemoteEnvironment::new(
        CodeExecutionServiceRpcUrl::new()?,
        CodeExecutionServiceRpcIdentity::new()?,
        settings.credentials,
        settings.channels,
    )
    .map_err(|error| {
        rootcause::report!("could not build the code execution service client: {error}")
    })?;
    Ok(Arc::new(environment))
}
