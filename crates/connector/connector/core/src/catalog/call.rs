//! Parts used on every call: where it may go (`HostLock`), how the credential
//! is put on (the signers), and what the answer says about the connection
//! (`StandardClassify`).

use std::collections::BTreeMap;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use http::header::{
    AUTHORIZATION, HeaderMap, HeaderName, HeaderValue, RETRY_AFTER, WWW_AUTHENTICATE,
};
use url::Url;

use super::invalid;
use super::template::{UrlTemplate, check_caller_path};
use crate::model::{ConnectionConfig, Credential, Error, Result, Scope};
use crate::provider::{Classify, Endpoints, Signer, Verdict};

/// What `Retry-After` defaults to when a rate limit names none.
const DEFAULT_RETRY_AFTER_SECS: u64 = 60;

// =====================================================================
// Endpoints: the host lock
// =====================================================================

/// Where a connection's requests may go.
///
/// - A path goes under `base` (its host and path filled from the
///   connection's config, each value checked again here). For an MCP
///   provider, `/` is the MCP endpoint under the base URL.
/// - An absolute URL (a base-URL override) goes only to a host in
///   `allowed`, exactly as written there: https, the default port, no
///   userinfo, no IP literal. The base URL's own host is not an override.
pub(crate) struct HostLock {
    pub(crate) base: UrlTemplate,
    pub(crate) allowed: Vec<String>,
    /// The MCP endpoint's path under the base URL, e.g. `/mcp`.
    pub(crate) mcp_endpoint: Option<String>,
}

impl HostLock {
    fn under_base(&self, config: &ConnectionConfig, path_and_query: &str) -> Result<Url> {
        check_caller_path(path_and_query)?;
        let host = self.base.host.fill(&config.0)?;
        let base_path = self.base.path.fill(&config.0)?;
        let (path, query) = match path_and_query.split_once('?') {
            Some((p, q)) => (p, Some(q)),
            None => (path_and_query, None),
        };
        let path = match (&self.mcp_endpoint, path) {
            (Some(endpoint), "/") => endpoint.as_str(),
            _ => path,
        };
        let mut s = format!("https://{host}{base_path}{path}");
        if let Some(q) = query {
            s.push('?');
            s.push_str(q);
        }
        let url = Url::parse(&s).map_err(|_| invalid("bad path"))?;
        let under = base_path.is_empty()
            || url.path() == base_path
            || url.path().starts_with(&format!("{base_path}/"));
        if url.host_str() != Some(host.as_str())
            || url.port().is_some()
            || !url.username().is_empty()
            || !under
        {
            return Err(invalid("the path left the provider's API"));
        }
        Ok(url)
    }

    fn overridden(&self, uri: &http::Uri) -> Result<Url> {
        let refused = || invalid("that URL is not one of the provider's allowed hosts");
        let scheme = uri.scheme_str().unwrap_or_default();
        let authority = uri.authority().ok_or_else(refused)?;
        if !scheme.eq_ignore_ascii_case("https")
            || authority.as_str().contains('@')
            || authority.port().is_some()
            || authority.as_str().contains(':')
        {
            return Err(refused());
        }
        let host = authority.host().to_ascii_lowercase();
        if !self.allowed.contains(&host) {
            return Err(refused());
        }
        let path_and_query = uri.path_and_query().map_or("/", |p| p.as_str());
        check_caller_path(path_and_query)?;
        let url = Url::parse(&format!("https://{host}{path_and_query}")).map_err(|_| refused())?;
        if url.host_str() != Some(host.as_str())
            || url.port().is_some()
            || !url.username().is_empty()
        {
            return Err(refused());
        }
        Ok(url)
    }
}

impl Endpoints for HostLock {
    fn resolve(&self, config: &ConnectionConfig, uri: &http::Uri) -> Result<Url> {
        if uri.scheme().is_none() && uri.authority().is_none() {
            let path_and_query = uri.path_and_query().map_or("/", |p| p.as_str());
            self.under_base(config, path_and_query)
        } else {
            self.overridden(uri)
        }
    }
}

// =====================================================================
// Signers, one per AuthDef
// =====================================================================

/// The secret a bearer-like scheme sends: an access token or a key.
fn token_of(c: &Credential) -> Result<&str> {
    match c {
        Credential::Token { access, .. } | Credential::Key(access) => Ok(&access.0),
        Credential::ClientCredentials {
            token: Some((access, _)),
            ..
        } => Ok(&access.0),
        _ => Err(Error::Unavailable),
    }
}

pub(crate) fn sensitive(v: &str) -> Result<HeaderValue> {
    let mut v = HeaderValue::from_str(v).map_err(|_| Error::Unavailable)?;
    v.set_sensitive(true);
    Ok(v)
}

/// `Authorization: Bearer <token>`.
pub(crate) struct BearerSigner;

impl Signer for BearerSigner {
    fn sign(
        &self,
        c: &Credential,
        _: &ConnectionConfig,
        req: &mut http::Request<Bytes>,
    ) -> Result<()> {
        let v = sensitive(&format!("Bearer {}", token_of(c)?))?;
        req.headers_mut().insert(AUTHORIZATION, v);
        Ok(())
    }
}

/// A named header from a template, e.g. `X-Shopify-Access-Token: {token}`.
pub(crate) struct HeaderSigner {
    pub(crate) name: HeaderName,
    pub(crate) template: String,
}

/// The one placeholder a header template may hold.
pub(crate) const TOKEN_PLACEHOLDER: &str = "{token}";

impl Signer for HeaderSigner {
    fn sign(
        &self,
        c: &Credential,
        _: &ConnectionConfig,
        req: &mut http::Request<Bytes>,
    ) -> Result<()> {
        let v = sensitive(&self.template.replace(TOKEN_PLACEHOLDER, token_of(c)?))?;
        req.headers_mut().insert(self.name.clone(), v);
        Ok(())
    }
}

/// A query parameter, e.g. `?api_key=…`. Any value the caller sent under the
/// same name is dropped first. The rest of the query is kept byte for byte.
pub(crate) struct QuerySigner {
    pub(crate) name: String,
}

impl Signer for QuerySigner {
    fn sign(
        &self,
        c: &Credential,
        _: &ConnectionConfig,
        req: &mut http::Request<Bytes>,
    ) -> Result<()> {
        let token = token_of(c)?;
        let uri = req.uri().to_string();
        let (base, query) = uri.split_once('?').unwrap_or((&uri, ""));
        let mut kept: Vec<String> = query
            .split('&')
            .filter(|kv| !kv.is_empty())
            .filter(|kv| {
                let key = kv.split('=').next().unwrap_or_default();
                url::form_urlencoded::parse(key.as_bytes())
                    .next()
                    .is_none_or(|(k, _)| k != self.name.as_str())
            })
            .map(str::to_owned)
            .collect();
        kept.push(
            url::form_urlencoded::Serializer::new(String::new())
                .append_pair(&self.name, token)
                .finish(),
        );
        *req.uri_mut() = format!("{base}?{}", kept.join("&"))
            .parse()
            .map_err(|_| Error::Unavailable)?;
        Ok(())
    }
}

/// `Authorization: Basic`, from a username and password, or from a key sent as
/// the username with an empty password (Stripe's style).
pub(crate) struct BasicSigner;

impl Signer for BasicSigner {
    fn sign(
        &self,
        c: &Credential,
        _: &ConnectionConfig,
        req: &mut http::Request<Bytes>,
    ) -> Result<()> {
        let pair = match c {
            Credential::Basic { username, password } => format!("{username}:{}", password.0),
            Credential::Key(k) => format!("{}:", k.0),
            _ => return Err(Error::Unavailable),
        };
        let v = sensitive(&format!("Basic {}", STANDARD.encode(pair)))?;
        req.headers_mut().insert(AUTHORIZATION, v);
        Ok(())
    }
}

/// Adds the headers every call needs (`Notion-Version`), unless the caller
/// set them, then signs.
pub(crate) struct WithHeaders {
    pub(crate) headers: HeaderMap,
    pub(crate) inner: Box<dyn Signer>,
}

impl Signer for WithHeaders {
    fn sign(
        &self,
        c: &Credential,
        config: &ConnectionConfig,
        req: &mut http::Request<Bytes>,
    ) -> Result<()> {
        for (k, v) in &self.headers {
            if !req.headers().contains_key(k) {
                req.headers_mut().insert(k.clone(), v.clone());
            }
        }
        self.inner.sign(c, config, req)
    }
}

// =====================================================================
// Classify: status codes plus RFC 6750 WWW-Authenticate
// =====================================================================

/// Used by every provider unless a hook replaces it.
///
/// | Response | Verdict |
/// |---|---|
/// | 401 or 403 with `error="insufficient_scope"` | `MissingScope` from the challenge's `scope` |
/// | 401 otherwise (`invalid_token`, or no challenge) | `Expired` (the core refreshes once, then asks for reauth) |
/// | 403 otherwise | `Fine`: no access to that resource, which is the provider's answer |
/// | 429 | `RateLimited`, from `Retry-After` seconds, else 60 |
/// | anything else | `Fine` |
pub(crate) struct StandardClassify;

impl Classify for StandardClassify {
    fn classify(&self, head: &http::response::Parts, _: &[u8]) -> Verdict {
        standard_verdict(head)
    }
}

pub(crate) fn standard_verdict(head: &http::response::Parts) -> Verdict {
    let bearer = bearer_challenge(&head.headers);
    let error = bearer
        .as_ref()
        .and_then(|p| p.get("error"))
        .map(String::as_str);
    let scopes = || {
        let s = bearer
            .as_ref()
            .and_then(|p| p.get("scope"))
            .map(String::as_str)
            .unwrap_or_default();
        s.split_whitespace()
            .map(|s| Scope(s.into()))
            .collect::<Vec<_>>()
    };
    match head.status.as_u16() {
        401 | 403 if error == Some("insufficient_scope") => Verdict::MissingScope(scopes()),
        401 => Verdict::Expired,
        429 => Verdict::RateLimited {
            retry_after_secs: retry_after(&head.headers),
        },
        _ => Verdict::Fine,
    }
}

/// `Retry-After` in seconds, else 60. (An HTTP date is read as absent.)
pub(crate) fn retry_after(h: &HeaderMap) -> u64 {
    h.get(RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(DEFAULT_RETRY_AFTER_SECS)
}

/// The parameters of the `Bearer` challenge, if any `WWW-Authenticate` has one.
pub(crate) fn bearer_challenge(h: &HeaderMap) -> Option<BTreeMap<String, String>> {
    h.get_all(WWW_AUTHENTICATE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(challenges)
        .find(|(scheme, _)| scheme == "bearer")
        .map(|(_, params)| params)
}

/// Parses `Basic realm="a", Bearer error="invalid_token", scope="x y"` into
/// challenges (RFC 9110 §11.6.1). Lenient: junk ends the parse, never loops.
pub(crate) fn challenges(s: &str) -> Vec<(String, BTreeMap<String, String>)> {
    let b = s.as_bytes();
    let (mut i, mut out) = (0, Vec::new());
    loop {
        while b.get(i).is_some_and(|c| matches!(c, b' ' | b'\t' | b',')) {
            i += 1;
        }
        let scheme = token(b, &mut i);
        if scheme.is_empty() {
            break;
        }
        let mut params = BTreeMap::new();
        loop {
            let save = i;
            skip_ws(b, &mut i);
            let name = token(b, &mut i);
            skip_ws(b, &mut i);
            if name.is_empty() || b.get(i) != Some(&b'=') {
                i = save;
                break;
            }
            i += 1;
            skip_ws(b, &mut i);
            let value = if b.get(i) == Some(&b'"') {
                quoted(b, &mut i)
            } else {
                token(b, &mut i)
            };
            params.insert(name.to_ascii_lowercase(), value);
            skip_ws(b, &mut i);
            if b.get(i) == Some(&b',') {
                i += 1;
            } else {
                break;
            }
        }
        out.push((scheme.to_ascii_lowercase(), params));
    }
    out
}

fn skip_ws(b: &[u8], i: &mut usize) {
    while b.get(*i).is_some_and(|c| matches!(c, b' ' | b'\t')) {
        *i += 1;
    }
}

fn token(b: &[u8], i: &mut usize) -> String {
    let start = *i;
    while b
        .get(*i)
        .is_some_and(|c| c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(c))
    {
        *i += 1;
    }
    String::from_utf8_lossy(b.get(start..*i).unwrap_or_default()).into_owned()
}

fn quoted(b: &[u8], i: &mut usize) -> String {
    let mut out = Vec::new();
    *i += 1; // opening quote
    while let Some(&c) = b.get(*i) {
        if c == b'"' {
            break;
        }
        let c = match (c, b.get(*i + 1)) {
            (b'\\', Some(&next)) => {
                *i += 1;
                next
            }
            _ => c,
        };
        out.push(c);
        *i += 1;
    }
    *i = (*i + 1).min(b.len()); // closing quote, if there is one
    String::from_utf8_lossy(&out).into_owned()
}
