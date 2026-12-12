//! Where the service finds its binaries and state, fixed by the image
//! (`docker/Dockerfile*`) and the entrypoint, and the few values it loads:
//! its internal RPC certificate (`InternalRpcCredentials`) and [`Config`].

use std::path::PathBuf;

use code_execution_sandbox::launcher::{SandboxConfig, default_pool};

/// bubblewrap, from Debian's package.
pub const BWRAP: &str = "/usr/bin/bwrap";
/// The pinned Deno, installed by the image.
pub const DENO: &str = "/usr/local/bin/deno";
/// The sandbox init's file name, next to the service binary.
pub const INIT: &str = "code_sandbox_init";
/// The state directory the entrypoint makes and hands to the service.
pub const STATE_DIR: &str = "/run/code-execution";
/// The V8 heap of each program, in MiB (as in the harness before).
pub const HEAP_MB: u32 = 128;
/// The health port (`/health`).
pub const HEALTH_PORT: u16 = 8080;

/// The launcher's configuration in the service's container.
pub fn sandbox_config() -> Result<SandboxConfig, rootcause::Report> {
    let exe = std::env::current_exe()?;
    let init = exe
        .parent()
        .map(|dir| dir.join(INIT))
        .ok_or_else(|| rootcause::report!("the service binary has no directory"))?;
    Ok(SandboxConfig {
        bwrap: PathBuf::from(BWRAP),
        deno: PathBuf::from(DENO),
        init,
        state_dir: PathBuf::from(STATE_DIR),
        cgroups: PathBuf::from(code_execution_sandbox::cgroup::SANDBOXES),
        heap_mb: HEAP_MB,
        pool: default_pool(),
        uid_slots: true,
    })
}

/// What the service loads besides its RPC certificate. Nothing in it comes
/// from a hand-set Doppler value: the SDK hosts it checks runs against are
/// typed service URLs (`code_execution_core::sdk_endpoints`), as in the
/// harness, so [`EndpointGuard`] sees the same hosts in every environment.
///
/// [`EndpointGuard`]: crate::endpoint_guard::EndpointGuard
#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct Config {
    /// The environment (`ENVIRONMENT`, set by the host's `docker run`);
    /// unset reads as production, the strictest.
    #[macro_config_default(macro_env::Environment::new_or_prod())]
    pub environment: macro_env::Environment,
}

/// The gRPC port (`CodeExecutionServiceRpcUrl`'s, in every environment).
pub const RPC_PORT: u16 = 8449;
