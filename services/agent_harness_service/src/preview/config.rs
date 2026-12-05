//! Typed deployment configuration, loaded through macro_env_var by MacroConfig.
use macro_env::Environment;

#[cfg(test)]
#[path = "config/test.rs"]
mod test;

#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct Config {
    #[macro_config_default(Environment::new_or_prod())]
    pub environment: Environment,
    pub internal_api_key: String,
    /// Persistent OpenSSH ed25519 server private key (Doppler secret).
    pub preview_ssh_host_key: String,
    pub preview_domain: String,
    pub preview_ssh_host: String,
    /// Local stacks only: Cloudflare quick-tunnel hostname fronting the SSH listener,
    /// so an agent running off this machine can still reach it.
    pub preview_ssh_proxy_host: Option<String>,
    #[macro_config_default(22)]
    pub preview_ssh_public_port: u16,
    #[macro_config_default(443)]
    pub preview_https_port: u16,
    #[macro_config_default(8111)]
    pub preview_http_port: u16,
    #[macro_config_default(2222)]
    pub preview_ssh_port: u16,
    /// `PREVIEW_DEPLOYMENT`; `xtask_local` sets `local_stack`.
    #[macro_config_default(PreviewDeployment::Gateway)]
    pub preview_deployment: PreviewDeployment,
}

/// Which addresses reach this gateway.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewDeployment {
    /// Control requests arrive only at `PreviewGatewayUrl`'s host.
    Gateway,
    /// A local stack: control requests may also arrive at the app's host or
    /// loopback, and agents in Docker reach SSH at `preview-gateway:2222`.
    LocalStack,
}
