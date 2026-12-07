//! The service's client at an MCP authorization server.
//!
//! In the MCP spec's order: the service's Client ID Metadata Document when
//! the authorization server takes one (a public client; nothing stored),
//! unless the definition prefers a registration and the server offers one;
//! else the client registered at that issuer before (`ClientRegistry`,
//! which also holds clients an operator registered by hand); else a new
//! dynamic registration (RFC 7591), made current with `put_if_absent` so
//! two first connects at once both use the winner. Otherwise a clear
//! refusal. Secrets live only in the registry: sessions and connections hold
//! the client ID, and every token request looks the client up again.

use bytes::Bytes;
use serde::Deserialize;
use url::Url;

use super::CLIENT_NAME;
use super::discovery::{AuthServerMetadata, https};
use crate::model::{ClientAuth, ClientId, Error, OAuthClient, Result, Secret};
use crate::ports::outbound::{ClientRegistry, Transport};
use crate::service::CLIENT_METADATA_PATH;

const BASIC: &str = "client_secret_basic";
const POST: &str = "client_secret_post";
const NONE: &str = "none";

/// The service's client ID at an authorization server that takes Client ID
/// Metadata Documents: the document's URL on the flow's callback origin.
pub(crate) fn cimd_client(callback: &Url) -> OAuthClient {
    let mut url = callback.clone();
    url.set_path(CLIENT_METADATA_PATH);
    url.set_query(None);
    url.set_fragment(None);
    public(ClientId(url.to_string()))
}

fn public(id: ClientId) -> OAuthClient {
    OAuthClient {
        id,
        secret: None,
        auth: ClientAuth::None,
    }
}

/// Where Macro Connect served a per-customer metadata document:
/// `/v1/oauth/clients/{32 lowercase hex}/client-metadata.json`.
const PARTITIONED_PREFIX: &str = "/v1/oauth/clients/";
const PARTITIONED_SUFFIX: &str = "/client-metadata.json";
const PARTITION_LEN: usize = 32;

/// Whether `id` is one of the service's metadata-document URLs (the shared
/// one, or a per-customer one migrated grants were issued to): a public
/// client with nothing in the registry. Treating some other https URL with
/// that path as public only means no secret goes with it.
fn is_cimd(id: &ClientId) -> bool {
    let Ok(url) = Url::parse(&id.0) else {
        return false;
    };
    if url.scheme() != "https" || url.query().is_some() || url.fragment().is_some() {
        return false;
    }
    let path = url.path();
    let partition = path
        .strip_prefix(PARTITIONED_PREFIX)
        .and_then(|rest| rest.strip_suffix(PARTITIONED_SUFFIX));
    let is_partition = |p: &str| {
        p.len() == PARTITION_LEN
            && p.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    path == CLIENT_METADATA_PATH || partition.is_some_and(is_partition)
}

/// Picks or registers the client new grants at `auth` use.
pub(crate) async fn client_for(
    registry: &dyn ClientRegistry,
    http: &dyn Transport,
    callback: &Url,
    auth: &AuthServerMetadata,
    prefer_registration: bool,
) -> Result<OAuthClient> {
    let registers = prefer_registration && auth.registration_endpoint.is_some();
    if auth.client_id_metadata_document_supported && !registers {
        return Ok(cimd_client(callback));
    }
    let issuer = https("issuer", &auth.issuer)?;
    if let Some(client) = registry.current(&issuer).await? {
        return Ok(client);
    }
    let Some(endpoint) = &auth.registration_endpoint else {
        return Err(Error::Invalid(format!(
            "Can't connect: this MCP server's sign-in ({}) doesn't let new apps register. It supports \
             neither Client ID Metadata Documents nor dynamic client registration. Ask the server's \
             owner to turn one on, or ask Macro to register with it.",
            auth.issuer
        )));
    };
    let registered = register(http, auth, endpoint, callback).await?;
    registry.put_if_absent(&issuer, registered).await
}

/// The client a grant was issued to, by ID: a CIMD client, or one in the
/// registry under `issuer` (current or replaced). `None` when it is gone.
pub(crate) async fn issuing_client(
    registry: &dyn ClientRegistry,
    issuer: &str,
    id: &ClientId,
) -> Result<Option<OAuthClient>> {
    if is_cimd(id) {
        return Ok(Some(public(id.clone())));
    }
    let issuer = https("issuer", issuer)?;
    registry.get(&issuer, id).await
}

#[derive(Deserialize)]
struct Registered {
    client_id: Option<String>,
    client_secret: Option<String>,
    token_endpoint_auth_method: Option<String>,
}

#[derive(Deserialize)]
struct Refused {
    error: Option<String>,
    error_description: Option<String>,
}

/// RFC 7591. Asks for a confidential client when the token endpoint takes a
/// client secret: the service is a server and can keep one.
#[tracing::instrument(skip_all, fields(issuer = %auth.issuer))]
async fn register(
    http: &dyn Transport,
    auth: &AuthServerMetadata,
    endpoint: &Url,
    callback: &Url,
) -> Result<OAuthClient> {
    let offered = |m: &str| auth.token_endpoint_auth_methods.iter().any(|x| x == m);
    let wanted = [BASIC, POST]
        .into_iter()
        .find(|m| offered(m))
        .unwrap_or(NONE);
    let body = serde_json::json!({
        "client_name": CLIENT_NAME,
        "redirect_uris": [callback.as_str()],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": wanted,
        "application_type": "web",
    });
    let req = http::Request::post(endpoint.as_str())
        .header(http::header::CONTENT_TYPE, "application/json")
        .header(http::header::ACCEPT, "application/json")
        .body(Bytes::from(body.to_string()))
        .map_err(|_| Error::Unavailable)?;
    let res = http.send(req).await?;
    let status = res.status().as_u16();
    if status == 429 || status >= 500 {
        return Err(Error::Unavailable);
    }

    if !(200..300).contains(&status) {
        let refused: Option<Refused> = serde_json::from_slice(res.body()).ok();
        let (error, description) = refused
            .map(|r| (r.error, r.error_description))
            .unwrap_or_default();
        return Err(Error::Invalid(format!(
            "{} refused to register Macro: {} {}",
            auth.issuer,
            error.unwrap_or_else(|| status.to_string()),
            description.unwrap_or_default()
        )));
    }

    let registered: Registered = serde_json::from_slice(res.body()).map_err(|_| {
        Error::Invalid(format!(
            "{} answered the registration with no JSON",
            auth.issuer
        ))
    })?;
    let id = registered.client_id.ok_or_else(|| {
        Error::Invalid(format!(
            "{} registered Macro but returned no client_id",
            auth.issuer
        ))
    })?;
    // What the server granted wins over what was asked; a secret with no
    // method named is RFC 7591's default, Basic.
    let auth_method = match (
        &registered.client_secret,
        registered.token_endpoint_auth_method.as_deref(),
    ) {
        (None, _) | (Some(_), Some(NONE)) => ClientAuth::None,
        (Some(_), Some(POST)) => ClientAuth::Post,
        (Some(_), _) => ClientAuth::Basic,
    };
    Ok(OAuthClient {
        id: ClientId(id),
        secret: registered.client_secret.map(Secret),
        auth: auth_method,
    })
}

#[cfg(test)]
mod test;
