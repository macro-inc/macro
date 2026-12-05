//! The addresses an agent teammate's brain reaches Macro at, as its computer
//! sees them: each service's canonical URL type, resolved afresh for every
//! enrollment (authentication_service) and every browser network the proxy
//! pool hands out (agent_harness_service). Local stacks override them per
//! fleet (`OVERRIDE_*`).

use macro_service_urls::{
    AgentHarnessEgressUrl, AgentHarnessServiceUrl, ApiGatewayUrl, AppServiceUrl, AuthServiceUrl,
    ConnectionGatewayWebsocketUrl, DocumentCognitionServiceUrl, DocumentStorageServiceUrl,
    McpServiceUrl, ScheduledActionServiceUrl, StaticFileServiceUrl, TelemetryIntakeUrl,
};

use crate::domain::{models::TeamAgentError, ports::EnrollmentEnvironment};

#[cfg(test)]
mod test;

/// The public gateway origin the brain's SDK calls.
pub const GATEWAY_KEY: &str = "MACRO_GATEWAY";
/// Macro's Anthropic gateway for brains, on the harness's egress listener.
pub const ANTHROPIC_BASE_URL_KEY: &str = "ANTHROPIC_BASE_URL";
/// Macro's call speech gateway for brains, on the same listener: the
/// runtime opens `ws(s)://…/stt` and `…/tts` under it.
pub const SPEECH_URL_KEY: &str = "MACRO_SPEECH_URL";

/// Where the agent's spans go (OTLP/HTTP), the standard OTel variable.
pub const TELEMETRY_KEY: &str = "OTEL_EXPORTER_OTLP_ENDPOINT";
/// The deployment the agent's spans are tagged with (`dev`, `prod`, `local`),
/// the name this service's own spans carry, so they land in one environment.
pub const TELEMETRY_ENVIRONMENT_KEY: &str = "OTEL_DEPLOYMENT_ENVIRONMENT";

/// Resolves [`EnrollmentEnvironment`] from the service URL types, in the
/// service's configured environment.
#[derive(Clone, Copy)]
pub struct AgentAddresses {
    /// The deployment the agent's spans are tagged with.
    pub environment: macro_service_urls::macro_env::Environment,
}

#[derive(Debug, thiserror::Error)]
#[error("{name} must be a computer-reachable URL without credentials, query or fragment")]
struct UnreachableAddress {
    name: &'static str,
}

fn is_loopback(url: &macro_service_urls::Url) -> bool {
    url.host_str().is_some_and(|host| {
        host.eq_ignore_ascii_case("localhost")
            || host.ends_with(".localhost")
            || host
                .trim_matches(['[', ']'])
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
    })
}

fn checked(name: &'static str, raw: &str, websocket: bool) -> Result<String, TeamAgentError> {
    let invalid = || TeamAgentError::internal(UnreachableAddress { name });
    let url = macro_service_urls::Url::parse(raw).map_err(|_| invalid())?;
    let scheme_ok = if websocket {
        matches!(url.scheme(), "ws" | "wss")
    } else {
        matches!(url.scheme(), "http" | "https")
    };
    url.host_str().ok_or_else(invalid)?;
    if !scheme_ok
        || is_loopback(&url)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid());
    }
    Ok(raw.trim_end_matches('/').to_owned())
}

/// A URL the agent only hands to people (its owner's browser opens it), so a
/// local stack's loopback web app is fine; it must still be plain http(s).
fn browser_url(name: &'static str, raw: &str) -> Result<String, TeamAgentError> {
    let invalid = || TeamAgentError::internal(UnreachableAddress { name });
    let url = macro_service_urls::Url::parse(raw).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid());
    }
    Ok(raw.trim_end_matches('/').to_owned())
}

/// The agent's telemetry intake and the deployment its spans are tagged
/// with, or neither when the intake is this machine's loopback, which a
/// computer can't reach (a local stack without a wired collector).
fn telemetry(
    raw: &str,
    environment: macro_service_urls::macro_env::Environment,
) -> Result<Vec<(&'static str, String)>, TeamAgentError> {
    let url = macro_service_urls::Url::parse(raw).map_err(|_| {
        TeamAgentError::internal(UnreachableAddress {
            name: TELEMETRY_KEY,
        })
    })?;
    if is_loopback(&url) {
        return Ok(Vec::new());
    }
    Ok(vec![
        (TELEMETRY_KEY, checked(TELEMETRY_KEY, raw, false)?),
        (TELEMETRY_ENVIRONMENT_KEY, environment.to_string()),
    ])
}

fn resolve(
    environment: macro_service_urls::macro_env::Environment,
) -> Result<Vec<(&'static str, String)>, TeamAgentError> {
    let storage = DocumentStorageServiceUrl::new().map_err(TeamAgentError::internal)?;
    let auth = AuthServiceUrl::new().map_err(TeamAgentError::internal)?;
    let cognition = DocumentCognitionServiceUrl::new().map_err(TeamAgentError::internal)?;
    let harness = AgentHarnessServiceUrl::new().map_err(TeamAgentError::internal)?;
    let scheduled = ScheduledActionServiceUrl::new().map_err(TeamAgentError::internal)?;
    let connection = ConnectionGatewayWebsocketUrl::new().map_err(TeamAgentError::internal)?;
    let mcp = McpServiceUrl::new().map_err(TeamAgentError::internal)?;
    let static_files = StaticFileServiceUrl::new().map_err(TeamAgentError::internal)?;
    let gateway = ApiGatewayUrl::new().map_err(TeamAgentError::internal)?;
    let egress = AgentHarnessEgressUrl::new().map_err(TeamAgentError::internal)?;
    let egress = checked(AgentHarnessEgressUrl::OVERRIDE_ENV_VAR_NAME, &egress, false)?;
    let app = AppServiceUrl::new().map_err(TeamAgentError::internal)?;
    let app = browser_url(AppServiceUrl::OVERRIDE_ENV_VAR_NAME, &app)?;
    let intake = TelemetryIntakeUrl::new().map_err(TeamAgentError::internal)?;
    let telemetry = telemetry(&intake, environment)?;
    Ok(vec![
        (
            DocumentStorageServiceUrl::OVERRIDE_ENV_VAR_NAME,
            checked(
                DocumentStorageServiceUrl::OVERRIDE_ENV_VAR_NAME,
                &storage,
                false,
            )?,
        ),
        (
            AuthServiceUrl::OVERRIDE_ENV_VAR_NAME,
            checked(AuthServiceUrl::OVERRIDE_ENV_VAR_NAME, &auth, false)?,
        ),
        (
            DocumentCognitionServiceUrl::OVERRIDE_ENV_VAR_NAME,
            checked(
                DocumentCognitionServiceUrl::OVERRIDE_ENV_VAR_NAME,
                &cognition,
                false,
            )?,
        ),
        (
            AgentHarnessServiceUrl::OVERRIDE_ENV_VAR_NAME,
            checked(
                AgentHarnessServiceUrl::OVERRIDE_ENV_VAR_NAME,
                &harness,
                false,
            )?,
        ),
        (
            ScheduledActionServiceUrl::OVERRIDE_ENV_VAR_NAME,
            checked(
                ScheduledActionServiceUrl::OVERRIDE_ENV_VAR_NAME,
                &scheduled,
                false,
            )?,
        ),
        (
            ConnectionGatewayWebsocketUrl::OVERRIDE_ENV_VAR_NAME,
            checked(
                ConnectionGatewayWebsocketUrl::OVERRIDE_ENV_VAR_NAME,
                &connection,
                true,
            )?,
        ),
        (
            McpServiceUrl::OVERRIDE_ENV_VAR_NAME,
            checked(McpServiceUrl::OVERRIDE_ENV_VAR_NAME, &mcp, false)?,
        ),
        // Not behind the gateway: where the agent reads the images people
        // send it and stores its own.
        (
            StaticFileServiceUrl::OVERRIDE_ENV_VAR_NAME,
            checked(
                StaticFileServiceUrl::OVERRIDE_ENV_VAR_NAME,
                &static_files,
                false,
            )?,
        ),
        (GATEWAY_KEY, checked(GATEWAY_KEY, &gateway, false)?),
        // The brain routes the agent's relay forwards (`/brain/captcha/*`,
        // `/brain/fireworks/*`) are under it.
        (AgentHarnessEgressUrl::OVERRIDE_ENV_VAR_NAME, egress.clone()),
        // Links the agent sends its owner (its screen, a session) open here.
        (AppServiceUrl::OVERRIDE_ENV_VAR_NAME, app),
        (ANTHROPIC_BASE_URL_KEY, format!("{egress}/brain/anthropic")),
        (SPEECH_URL_KEY, format!("{egress}/brain/inference")),
    ]
    .into_iter()
    .chain(telemetry)
    .collect())
}

impl EnrollmentEnvironment for AgentAddresses {
    fn environment(&self) -> Result<Vec<(&'static str, String)>, TeamAgentError> {
        resolve(self.environment)
    }
}
