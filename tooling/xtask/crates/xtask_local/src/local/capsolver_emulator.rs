//! The CapSolver emulator (`crates/testing/capsolver_emulator`) as part of a local
//! stack.
//!
//! The agent harness requires a CapSolver key, and a placeholder key sent to
//! CapSolver would fail every CAPTCHA task. A stack with no real key runs the
//! emulator instead, and the harness's CAPTCHA gateway sends its tasks there.
//! The emulator solves nothing: it answers the outcomes a test scripts
//! through its control API.
//!
//! A stack whose env carries a real key (Doppler, `--env-file`) talks to
//! CapSolver as before and does not start the emulator.

use std::collections::BTreeMap;

use super::Mode;
use super::instance::{Instance, Port};

/// The emulator's Compose service.
pub const SERVICE: &str = "capsolver_emulator";
/// The emulator's name on the services network.
const HOST: &str = "capsolver-emulator";
const CONTAINER_PORT: u16 = 8080;
/// The env var of the CapSolver key the agent harness requires.
pub const API_KEY_VAR: &str = "CAPSOLVER_API_KEY";
/// The key `BootStubEnv` gives the services so they start; no real key.
pub const PLACEHOLDER_API_KEY: &str = "local-capsolver-key";

/// Whether this stack runs the emulator in place of CapSolver: it is a
/// self-contained local stack, and its resolved env names no real key.
pub fn stands_in(mode: Mode, env: &BTreeMap<String, String>) -> bool {
    let real_key = env.get(API_KEY_VAR).is_some_and(|key| {
        let key = key.trim();
        !key.is_empty() && key != PLACEHOLDER_API_KEY
    });
    mode.spec().runs_local_infra && !real_key
}

/// The service URL override that sends the harness's CapSolver requests to
/// the emulator, and the placeholder key in place of a blank one, since the
/// harness refuses to start without a key.
pub fn env() -> BTreeMap<String, String> {
    BTreeMap::from([
        (
            "OVERRIDE_CAPSOLVER_API_URL".to_string(),
            format!("http://{HOST}:{CONTAINER_PORT}"),
        ),
        (API_KEY_VAR.to_string(), PLACEHOLDER_API_KEY.to_string()),
    ])
}

/// The emulator's command line inside the runtime image.
pub fn command() -> Vec<String> {
    vec![
        "/app/out/capsolver_emulator".to_string(),
        "--listen".to_string(),
        format!("0.0.0.0:{CONTAINER_PORT}"),
    ]
}

/// The published port, where a test reaches the control API:
/// `<instance port>:<container port>`.
pub fn published_port(instance: &Instance) -> String {
    format!(
        "{}:{CONTAINER_PORT}",
        instance.port(Port::CapsolverEmulator)
    )
}

/// The emulator's network alias.
pub fn network_alias() -> &'static str {
    HOST
}

#[cfg(test)]
mod test;
