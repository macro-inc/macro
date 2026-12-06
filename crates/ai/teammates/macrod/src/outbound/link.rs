//! The dial-out link to the harness service's runtime gateway.

use agent_runtime_protocol_core::connection::RuntimeChannel;
use agent_runtime_protocol_outbound::websocket::connect_runtime;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use {
    agent_runtime_protocol_core::schema::v0::ACCEPTS_AGENTS_CHANGED,
    agent_runtime_protocol_core::schema::v0::ACCEPTS_APPLY_AGENT,
    agent_runtime_protocol_core::schema::v0::ACCEPTS_BROWSER_NETWORK_KEY,
    agent_runtime_protocol_core::schema::v0::RUNTIME_ACCEPTS_HEADER,
};

/// Present on an image that installs the browser network's key apart from
/// the agent's environment, readable by root alone
/// (`nix/macro-box/_agent-inbox.nix`). macrod lists
/// [`ACCEPTS_BROWSER_NETWORK_KEY`] only when its image has it.
pub const IMAGE_KEEPS_BROWSER_NETWORK_KEY: &str = "/etc/macro-box/keeps-browser-network-key";

/// Dial the runtime gateway, presenting the harness credential. A WebSocket
/// upgrade is an ordinary HTTP request, so the same header every other
/// harness call uses works here too.
pub async fn dial(
    gateway_url: &str,
    harness_token: &str,
) -> Result<RuntimeChannel, tokio_tungstenite::tungstenite::Error> {
    let mut request = gateway_url.into_client_request()?;
    let headers = request.headers_mut();
    let token = harness_token.parse().map_err(bad_header)?;
    headers.insert(crate::config::HARNESS_TOKEN_HEADER, token);
    // The service sends the optional messages this daemon handles only
    // because it lists them here; the browser network's key only to a
    // computer whose image says it keeps it from the agent.
    let mut accepts = vec![ACCEPTS_AGENTS_CHANGED, ACCEPTS_APPLY_AGENT];
    if std::path::Path::new(IMAGE_KEEPS_BROWSER_NETWORK_KEY).exists() {
        accepts.push(ACCEPTS_BROWSER_NETWORK_KEY);
    }
    let accepts = accepts.join(",");
    headers.insert(RUNTIME_ACCEPTS_HEADER, accepts.parse().map_err(bad_header)?);
    let (stream, _response) = tokio_tungstenite::connect_async(request).await?;
    Ok(connect_runtime(stream))
}

fn bad_header(
    _: tokio_tungstenite::tungstenite::http::header::InvalidHeaderValue,
) -> tokio_tungstenite::tungstenite::Error {
    tokio_tungstenite::tungstenite::Error::Url(
        tokio_tungstenite::tungstenite::error::UrlError::UnableToConnect(
            "the harness credential is not a valid header value".to_owned(),
        ),
    )
}
