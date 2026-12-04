//! Remove configured MCP header values from inbound frames before recording them.

use agent_client_protocol::schema::v1::McpServer;
use agent_runtime_protocol::domain::schema::v0::ToServerMessage;
use secret_masking::{KnownSecret, Masker};

const MIN_SECRET_LENGTH: usize = 16;

/// `message` without any header value of `servers`, or `None` when that could
/// not be established and the frame must not be recorded.
pub(super) fn redact_inbound_credentials(
    message: ToServerMessage,
    servers: &[McpServer],
) -> Option<ToServerMessage> {
    let mut secrets = Vec::new();
    for server in servers {
        let headers = match server {
            McpServer::Http(server) => &server.headers,
            McpServer::Sse(server) => &server.headers,
            _ => continue,
        };
        for header in headers {
            if header.value.len() >= MIN_SECRET_LENGTH {
                secrets.push(header.value.as_str());
            }
            if let Some(token) = header.value.strip_prefix("Bearer ")
                && token.len() >= MIN_SECRET_LENGTH
            {
                secrets.push(token);
            }
        }
    }
    if secrets.is_empty() {
        return Some(message);
    }

    let scrubbed = scrubbed_json(&message, secrets);
    match scrubbed {
        Ok(None) => Some(message),
        Ok(Some(scrubbed)) => Some(scrubbed),
        Err(error) => {
            // Never the error's text: a parse error can quote the frame.
            tracing::warn!(
                category = ?error.classify(),
                "dropping an inbound session frame that could not be scrubbed"
            );
            None
        }
    }
}

/// The frame with `secrets` masked, or `None` when it holds none of them.
/// Each is masked as it reads in JSON, so the frame's structure survives.
fn scrubbed_json(
    message: &ToServerMessage,
    secrets: Vec<&str>,
) -> serde_json::Result<Option<ToServerMessage>> {
    let serialized = serde_json::to_string(message)?;
    let escaped = secrets
        .into_iter()
        .map(|secret| -> serde_json::Result<String> {
            let quoted = serde_json::to_string(secret)?;
            let inner = quoted
                .strip_prefix('"')
                .and_then(|inner| inner.strip_suffix('"'));
            Ok(inner.unwrap_or(&quoted).to_owned())
        })
        .collect::<serde_json::Result<Vec<_>>>()?;
    let masker = Masker::new(
        escaped
            .iter()
            .map(|value| KnownSecret { name: None, value }),
    );

    let masked = masker.mask_known(&serialized);
    if masked.count == 0 {
        return Ok(None);
    }
    serde_json::from_str(&masked.text).map(Some)
}

#[cfg(test)]
mod test;
