//! Who consented, where the authorization server says: the `id_token` of
//! the token response (OpenID Connect), else its userinfo endpoint. Only
//! identification, never authentication: nothing is verified (the token
//! came straight from the token endpoint over TLS), and a missing or
//! unreadable answer just leaves the account to the server or a definition's
//! identify tool. The claims are never logged.
//!
//! The connect method saves what it found in the grant's config under
//! [`ACCOUNT_ID`] and [`ACCOUNT_LABEL`]; `McpIdentify` reads them.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use bytes::Bytes;
use serde_json::Value;
use url::Url;

use super::oauth::sensitive;
use crate::model::Credential;
use crate::ports::outbound::Transport;

/// Config key: the account ID the authorization server named.
pub(crate) const ACCOUNT_ID: &str = "mcp_account_id";
/// Config key: the account's label, from the same answer.
pub(crate) const ACCOUNT_LABEL: &str = "mcp_account_label";
/// Labels and IDs longer than this are cut (a claim is free text).
const MAX_LEN: usize = 200;

/// An account named by the authorization server or a tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Named {
    pub(crate) id: String,
    pub(crate) label: String,
}

/// The account an ID token names: `sub`, labelled by `email`, `name` or
/// `preferred_username`. `None` when it isn't a JWT with a `sub`.
pub(crate) fn from_id_token(id_token: &str) -> Option<Named> {
    let mut parts = id_token.split('.');
    let (_header, payload) = (parts.next()?, parts.next()?);
    let bytes = URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    let claims: Value = serde_json::from_slice(&bytes).ok()?;
    from_claims(&claims, &["sub"])
}

/// The account a userinfo answer names: OpenID Connect's `sub`, or an `id`
/// (non-OIDC userinfo such as Todoist's), with the same labels.
fn from_userinfo(claims: &Value) -> Option<Named> {
    from_claims(claims, &["sub", "id"])
}

fn from_claims(claims: &Value, ids: &[&str]) -> Option<Named> {
    let id = ids.iter().find_map(|k| scalar(claims.get(*k)?))?;
    let label = ["email", "name", "preferred_username", "full_name"]
        .iter()
        .find_map(|k| scalar(claims.get(*k)?))
        .unwrap_or_else(|| id.clone());
    Some(Named { id, label })
}

/// A non-empty string or a number, as text, cut to [`MAX_LEN`].
pub(crate) fn scalar(v: &Value) -> Option<String> {
    let s = match v {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    (!s.is_empty()).then(|| s.chars().take(MAX_LEN).collect())
}

/// Whether the token may go to `userinfo`: over https only, to the issuer's
/// own host, the MCP
/// server's, or a subdomain of the issuer's domain (`api.vercel.com` for
/// `vercel.com`). The token is the user's; it goes nowhere else.
fn may_send_to(userinfo: &Url, issuer: &Url, server: &Url) -> bool {
    if userinfo.scheme() != "https" {
        return false;
    }
    let Some(host) = userinfo.host_str() else {
        return false;
    };
    let issuer_host = issuer.host_str().unwrap_or_default();
    if host == issuer_host || Some(host) == server.host_str() {
        return true;
    }
    let mut domains = vec![issuer_host.to_owned()];
    if let Some((_, parent)) = issuer_host.split_once('.')
        && parent.contains('.')
    {
        domains.push(parent.to_owned());
    }
    domains.iter().any(|d| host.ends_with(&format!(".{d}")))
}

/// Asks the userinfo endpoint who `credential` belongs to. `None` on any
/// refusal or unreadable answer (servers often want an `openid` scope the
/// grant doesn't have).
pub(crate) async fn from_userinfo_endpoint(
    http: &dyn Transport,
    userinfo: &Url,
    issuer: &Url,
    server: &Url,
    credential: &Credential,
) -> Option<Named> {
    if !may_send_to(userinfo, issuer, server) {
        tracing::info!("connector.mcp_userinfo_off_domain");
        return None;
    }
    let Credential::Token { access, .. } = credential else {
        return None;
    };
    let req = http::Request::get(userinfo.as_str())
        .header(http::header::ACCEPT, "application/json")
        .header(
            http::header::AUTHORIZATION,
            sensitive(&format!("Bearer {}", access.0)).ok()?,
        )
        .body(Bytes::new())
        .ok()?;
    let res = http.send(req).await.ok()?;
    if !res.status().is_success() {
        tracing::info!(
            status = res.status().as_u16(),
            "connector.mcp_userinfo_refused"
        );
        return None;
    }
    let claims: Value = serde_json::from_slice(res.body()).ok()?;
    from_userinfo(&claims)
}

#[cfg(test)]
mod test;
