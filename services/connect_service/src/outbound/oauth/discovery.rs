//! Where a vendor's authorization server metadata comes from: RFC 9728
//! protected resource metadata first, then RFC 8414 / OpenID Connect
//! well-known documents at the server, then the 2025-03-26 default endpoints.
//!
//! Connect runs this itself, over its own capped client, rather than through
//! rmcp. rmcp 3 refuses a document whose issuer isn't exactly the path it was
//! fetched under, and vendors publish path-suffixed documents for a bare
//! issuer; `check_metadata` judges the issuer by origin instead. The order,
//! the probes, the same-origin redirect rule and the authorization server
//! address policy are the ones Connect has always had (rmcp 2.2's).

use std::net::{Ipv4Addr, Ipv6Addr};

use http::{
    StatusCode,
    header::{CONTENT_TYPE, LOCATION, WWW_AUTHENTICATE},
};
use rmcp::transport::auth::{AuthorizationMetadata, OAuthHttpClientError};
use url::{Host, Url};

use super::RmcpHttp;

const MAX_REDIRECTS: usize = 10;
const PROTOCOL_VERSION_HEADER: &str = "MCP-Protocol-Version";
const PROTOCOL_VERSION: &str = "2024-11-05";
const POST_PROBE_BODY: &str = concat!(
    r#"{"jsonrpc":"2.0","id":"auth-discovery","method":"initialize","params":{"#,
    r#""protocolVersion":"2024-11-05","capabilities":{},"#,
    r#""clientInfo":{"name":"rmcp-auth-discovery","version":"0.0.0"}}"#,
    r#"}"#
);
const CLOUD_METADATA_HOSTS: &[&str] = &[
    "metadata",
    "metadata.google.internal",
    "metadata.azure.internal",
];

type Response = http::Response<Vec<u8>>;

/// The metadata, and the last well-known authorization server document that
/// answered 200 on the way, which is where its issuer must live.
pub(super) struct Discovered {
    pub metadata: AuthorizationMetadata,
    pub fetched_from: Option<Url>,
}

/// The protected resource metadata names a resource other than the server.
#[derive(Debug, thiserror::Error)]
#[error("protected resource metadata names another resource")]
pub(super) struct ResourceMismatch;

pub(super) async fn discover(
    http: &RmcpHttp,
    base_url: &Url,
) -> Result<Discovered, ResourceMismatch> {
    let mut discovery = Discovery {
        http,
        base_url,
        metadata_url: None,
    };
    let metadata = match discovery.via_resource_metadata().await? {
        Some(metadata) => metadata,
        None => match discovery.at_server(base_url).await {
            Some(metadata) => metadata,
            None => legacy_metadata(base_url),
        },
    };
    Ok(Discovered {
        metadata,
        fetched_from: discovery.metadata_url,
    })
}

struct Discovery<'a> {
    http: &'a RmcpHttp,
    base_url: &'a Url,
    metadata_url: Option<Url>,
}

impl Discovery<'_> {
    async fn send(
        &mut self,
        request: http::Request<Vec<u8>>,
    ) -> Result<Response, OAuthHttpClientError> {
        let url = Url::parse(&request.uri().to_string()).ok();
        let response = self.http.send(request, false).await?;
        if response.status() == StatusCode::OK
            && let Some(url) = url.filter(|url| {
                url.path()
                    .contains("/.well-known/oauth-authorization-server")
                    || url.path().contains("/.well-known/openid-configuration")
            })
        {
            self.metadata_url = Some(url);
        }
        Ok(response)
    }

    /// A GET that follows redirects only within one origin.
    async fn get(&mut self, url: &Url) -> Result<Response, OAuthHttpClientError> {
        let mut current = url.clone();
        for _ in 0..MAX_REDIRECTS {
            let request = http::Request::builder()
                .method("GET")
                .uri(current.as_str())
                .header(PROTOCOL_VERSION_HEADER, PROTOCOL_VERSION)
                .body(Vec::new())?;
            let response = self.send(request).await?;
            if !response.status().is_redirection() {
                return Ok(response);
            }
            let Some(location) = response.headers().get(LOCATION) else {
                return Ok(response);
            };
            let next = current.join(location.to_str()?)?;
            if is_http_url(&next) && is_same_origin(&current, &next) {
                current = next;
                continue;
            }
            return Err(format!("OAuth discovery redirect to another origin: {next}").into());
        }
        Err(format!("OAuth discovery exceeded {MAX_REDIRECTS} redirects").into())
    }

    async fn via_resource_metadata(
        &mut self,
    ) -> Result<Option<AuthorizationMetadata>, ResourceMismatch> {
        let Some(resource_metadata_url) = self.resource_metadata_url().await else {
            return Ok(None);
        };
        let Some(resource_metadata) = self.resource_metadata(&resource_metadata_url).await else {
            return Ok(None);
        };
        let resource = resource_metadata
            .resource
            .as_deref()
            .ok_or(ResourceMismatch)?;
        if !resource_identifiers_match(self.base_url.as_str(), resource) {
            return Err(ResourceMismatch);
        }

        let candidates = resource_metadata.authorization_server.into_iter().chain(
            resource_metadata
                .authorization_servers
                .into_iter()
                .flatten(),
        );
        for candidate in candidates {
            let candidate = candidate.trim();
            if candidate.is_empty() {
                continue;
            }
            let Ok(candidate_url) =
                Url::parse(candidate).or_else(|_| resource_metadata_url.join(candidate))
            else {
                continue;
            };
            if !is_allowed_authorization_server_url(self.base_url, &candidate_url) {
                tracing::warn!("authorization server metadata URL refused");
                continue;
            }
            let metadata = if candidate_url.path().contains("/.well-known/") {
                self.metadata_at(&candidate_url).await
            } else {
                self.at_server(&candidate_url).await
            };
            if metadata.is_some() {
                return Ok(metadata);
            }
        }
        Ok(None)
    }

    async fn at_server(&mut self, server: &Url) -> Option<AuthorizationMetadata> {
        for url in discovery_urls(server) {
            if let Some(metadata) = self.metadata_at(&url).await {
                return Some(metadata);
            }
        }
        None
    }

    /// The document at `url`, or nothing to try the next candidate.
    async fn metadata_at(&mut self, url: &Url) -> Option<AuthorizationMetadata> {
        let response = self.get(url).await.ok()?;
        if response.status() != StatusCode::OK {
            return None;
        }
        serde_json::from_slice(response.body()).ok()
    }

    async fn resource_metadata_url(&mut self) -> Option<Url> {
        let base_url = self.base_url.clone();
        if let Some(url) = self.probe(&base_url, true).await {
            return Some(url);
        }
        // https://www.rfc-editor.org/rfc/rfc9728.html#name-obtaining-protected-resourc
        for path in well_known_paths(base_url.path(), "oauth-protected-resource") {
            let mut url = base_url.clone();
            url.set_query(None);
            url.set_fragment(None);
            url.set_path(&path);
            if let Some(url) = self.probe(&url, false).await {
                return Some(url);
            }
        }
        None
    }

    /// Where `url` says its resource metadata is: itself on a 200, or the
    /// `resource_metadata` of its 401 challenge (RFC 9728 section 5.1).
    async fn probe(&mut self, url: &Url, post_probe: bool) -> Option<Url> {
        let response = self.get(url).await.ok()?;
        match response.status() {
            StatusCode::OK => Some(url.clone()),
            StatusCode::UNAUTHORIZED => self.challenge_metadata_url(&response),
            StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED if post_probe => {
                let request = http::Request::builder()
                    .method("POST")
                    .uri(url.as_str())
                    .header(PROTOCOL_VERSION_HEADER, PROTOCOL_VERSION)
                    .header(CONTENT_TYPE, "application/json")
                    .body(POST_PROBE_BODY.as_bytes().to_vec())
                    .ok()?;
                let response = self.send(request).await.ok()?;
                (response.status() == StatusCode::UNAUTHORIZED)
                    .then(|| self.challenge_metadata_url(&response))
                    .flatten()
            }
            _ => None,
        }
    }

    fn challenge_metadata_url(&self, response: &Response) -> Option<Url> {
        response
            .headers()
            .get_all(WWW_AUTHENTICATE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .find_map(|value| challenge_resource_metadata(value, self.base_url))
    }

    async fn resource_metadata(&mut self, url: &Url) -> Option<ResourceMetadata> {
        let response = self.get(url).await.ok()?;
        if response.status() != StatusCode::OK {
            return None;
        }
        serde_json::from_slice(response.body()).ok()
    }
}

#[derive(serde::Deserialize)]
struct ResourceMetadata {
    resource: Option<String>,
    authorization_server: Option<String>,
    authorization_servers: Option<Vec<String>>,
}

fn legacy_metadata(base_url: &Url) -> AuthorizationMetadata {
    let endpoint = |path: &str| {
        let mut url = base_url.clone();
        url.set_query(None);
        url.set_fragment(None);
        url.set_path(path);
        url.to_string()
    };
    let mut metadata = AuthorizationMetadata::default();
    metadata.authorization_endpoint = endpoint("/authorize");
    metadata.token_endpoint = endpoint("/token");
    metadata.registration_endpoint = Some(endpoint("/register"));
    metadata
}

/// The well-known authorization server documents for `server`, in the
/// order of MCP spec 2025-11-25 section 4.3.
fn discovery_urls(server: &Url) -> Vec<Url> {
    let trimmed = server.path().trim_start_matches('/').trim_end_matches('/');
    let paths = if trimmed.is_empty() {
        vec![
            "/.well-known/oauth-authorization-server".to_owned(),
            "/.well-known/openid-configuration".to_owned(),
        ]
    } else {
        vec![
            format!("/.well-known/oauth-authorization-server/{trimmed}"),
            format!("/.well-known/openid-configuration/{trimmed}"),
            format!("/{trimmed}/.well-known/openid-configuration"),
            "/.well-known/oauth-authorization-server".to_owned(),
        ]
    };
    paths
        .into_iter()
        .map(|path| {
            let mut url = server.clone();
            url.set_query(None);
            url.set_fragment(None);
            url.set_path(&path);
            url
        })
        .collect()
}

fn well_known_paths(base_path: &str, resource: &str) -> Vec<String> {
    let trimmed = base_path.trim_start_matches('/').trim_end_matches('/');
    let canonical = format!("/.well-known/{resource}");
    if trimmed.is_empty() {
        return vec![canonical];
    }
    let mut paths = Vec::new();
    for path in [
        format!("{canonical}/{trimmed}"),
        format!("/{trimmed}/.well-known/{resource}"),
        canonical,
    ] {
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    paths
}

/// The first usable `resource_metadata` of a `WWW-Authenticate` value:
/// same origin as the server only.
fn challenge_resource_metadata(header: &str, base_url: &Url) -> Option<Url> {
    let lowercase = header.to_ascii_lowercase();
    let key = "resource_metadata=";
    let mut offset = 0;
    while let Some(position) = lowercase[offset..].find(key) {
        let start = offset + position + key.len();
        let (value, consumed) = next_header_value(&header[start..])?;
        if let Some(url) = resource_metadata_url(&value, base_url) {
            return Some(url);
        }
        offset = start + consumed;
    }
    None
}

fn resource_metadata_url(value: &str, base_url: &Url) -> Option<Url> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let url = Url::parse(value).or_else(|_| base_url.join(value)).ok()?;
    if is_http_url(&url) && is_same_origin(base_url, &url) {
        Some(url)
    } else {
        tracing::warn!("cross-origin resource metadata URL refused");
        None
    }
}

/// A quoted string (with backslash escapes) or a token, and how many bytes
/// of `fragment` it took.
fn next_header_value(fragment: &str) -> Option<(String, usize)> {
    let trimmed = fragment.trim_start();
    let leading = fragment.len() - trimmed.len();
    if let Some(quoted) = trimmed.strip_prefix('"') {
        let mut escaped = false;
        let mut value = String::new();
        for (index, ch) in quoted.char_indices() {
            if escaped {
                value.push(ch);
                escaped = false;
                continue;
            }
            match ch {
                '\\' => escaped = true,
                '"' => return Some((value, leading + index + 2)),
                _ => value.push(ch),
            }
        }
        None
    } else {
        let end = trimmed
            .find(|c: char| c == ',' || c == ';' || c.is_whitespace())
            .unwrap_or(trimmed.len());
        Some((trimmed[..end].to_owned(), leading + end))
    }
}

fn is_http_url(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https") && url.host_str().is_some()
}

fn is_same_origin(base: &Url, candidate: &Url) -> bool {
    base.scheme() == candidate.scheme()
        && base
            .host_str()
            .zip(candidate.host_str())
            .is_some_and(|(base, candidate)| base.eq_ignore_ascii_case(candidate))
        && base.port_or_known_default() == candidate.port_or_known_default()
}

fn resource_identifiers_match(expected: &str, actual: &str) -> bool {
    expected == actual
        || (is_root_resource(expected) && actual == expected.trim_end_matches('/'))
        || (is_root_resource(actual) && expected == actual.trim_end_matches('/'))
        || root_resource_covers(actual, expected)
}

fn is_root_resource(value: &str) -> bool {
    Url::parse(value)
        .is_ok_and(|url| url.path() == "/" && url.query().is_none() && url.fragment().is_none())
}

fn root_resource_covers(root: &str, resource: &str) -> bool {
    let (Ok(root), Ok(resource)) = (Url::parse(root), Url::parse(resource)) else {
        return false;
    };
    root.path() == "/"
        && root.query().is_none()
        && root.fragment().is_none()
        && resource.path() != "/"
        && is_same_origin(&root, &resource)
}

/// An authorization server named by resource metadata may be anywhere but an
/// internal address, unless the server itself is on loopback and so is it.
/// IP literals are judged as addresses, brackets and all (rmcp 2.2 missed
/// `[::1]`, part of RUSTSEC-2026-0457).
fn is_allowed_authorization_server_url(base_url: &Url, url: &Url) -> bool {
    if !is_http_url(url) {
        return false;
    }
    let Some(host) = url.host() else {
        return false;
    };
    if !is_internal_host(&host) {
        return true;
    }
    base_url.host().is_some_and(|base| is_loopback_host(&base)) && is_loopback_host(&host)
}

fn is_internal_host(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(domain) => {
            let domain = domain.trim_end_matches('.').to_ascii_lowercase();
            domain == "localhost"
                || domain.ends_with(".localhost")
                || CLOUD_METADATA_HOSTS.contains(&domain.as_str())
        }
        Host::Ipv4(addr) => is_internal_ipv4(*addr),
        Host::Ipv6(addr) => is_internal_ipv6(*addr),
    }
}

fn is_internal_ipv4(addr: Ipv4Addr) -> bool {
    let octets = addr.octets();
    addr.is_private()
        || addr.is_loopback()
        || addr.is_link_local()
        || addr.is_broadcast()
        || addr.is_unspecified()
        || addr.is_multicast()
        || octets[0] == 0
        || (octets[0] == 100 && (64..=127).contains(&octets[1]))
        || (octets[0] == 198 && matches!(octets[1], 18 | 19))
}

fn is_internal_ipv6(addr: Ipv6Addr) -> bool {
    if let Some(mapped) = addr.to_ipv4_mapped() {
        return is_internal_ipv4(mapped);
    }
    let segments = addr.segments();
    addr.is_loopback()
        || addr.is_unspecified()
        || addr.is_multicast()
        || (segments[0] & 0xffc0) == 0xfe80
        || (segments[0] & 0xfe00) == 0xfc00
}

fn is_loopback_host(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(domain) => {
            let domain = domain.trim_end_matches('.').to_ascii_lowercase();
            domain == "localhost" || domain.ends_with(".localhost")
        }
        Host::Ipv4(addr) => addr.is_loopback(),
        Host::Ipv6(addr) => addr.is_loopback(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(value: &str) -> Url {
        Url::parse(value).unwrap()
    }

    fn paths(urls: Vec<Url>) -> Vec<String> {
        urls.into_iter().map(|url| url.path().to_owned()).collect()
    }

    #[test]
    fn a_server_with_a_path_tries_path_insertion_then_oidc_then_the_bare_document() {
        assert_eq!(
            paths(discovery_urls(&url("https://vendor.example/mcp/"))),
            [
                "/.well-known/oauth-authorization-server/mcp",
                "/.well-known/openid-configuration/mcp",
                "/mcp/.well-known/openid-configuration",
                "/.well-known/oauth-authorization-server",
            ]
        );
        assert_eq!(
            paths(discovery_urls(&url("https://vendor.example"))),
            [
                "/.well-known/oauth-authorization-server",
                "/.well-known/openid-configuration",
            ]
        );
    }

    #[test]
    fn protected_resource_paths_insert_append_then_fall_back() {
        assert_eq!(
            well_known_paths("/mcp", "oauth-protected-resource"),
            [
                "/.well-known/oauth-protected-resource/mcp",
                "/mcp/.well-known/oauth-protected-resource",
                "/.well-known/oauth-protected-resource",
            ]
        );
        assert_eq!(
            well_known_paths("/", "oauth-protected-resource"),
            ["/.well-known/oauth-protected-resource"]
        );
    }

    #[test]
    fn a_challenge_points_only_at_the_servers_own_origin() {
        let base = url("https://vendor.example/mcp");
        assert_eq!(
            challenge_resource_metadata(
                r#"Bearer error="invalid_token", resource_metadata="https://vendor.example/.well-known/oauth-protected-resource""#,
                &base,
            ),
            Some(url(
                "https://vendor.example/.well-known/oauth-protected-resource"
            ))
        );
        assert_eq!(
            challenge_resource_metadata(
                r#"Bearer resource_metadata="https://evil.example/x", resource_metadata=/prm"#,
                &base,
            ),
            Some(url("https://vendor.example/prm"))
        );
        assert_eq!(
            challenge_resource_metadata(
                r#"Bearer resource_metadata="http://169.254.169.254/""#,
                &base
            ),
            None
        );
        assert_eq!(challenge_resource_metadata("Bearer", &base), None);
    }

    #[test]
    fn authorization_servers_on_internal_addresses_are_refused_unless_both_are_loopback() {
        let public = url("https://vendor.example/mcp");
        for refused in [
            "http://127.0.0.1/",
            "http://localhost/",
            "http://10.0.0.1/",
            "http://192.168.1.1/",
            "http://169.254.169.254/",
            "http://metadata.google.internal/",
            "http://100.64.0.1/",
            "http://[::ffff:10.0.0.1]/",
            "http://[fd00::1]/",
            "http://[fe80::1]/",
            "http://[::1]:6379/",
            "ftp://auth.example/",
        ] {
            assert!(
                !is_allowed_authorization_server_url(&public, &url(refused)),
                "{refused}"
            );
        }
        assert!(is_allowed_authorization_server_url(
            &public,
            &url("https://auth.example/")
        ));
        let local = url("http://127.0.0.1:8080/mcp");
        assert!(is_allowed_authorization_server_url(
            &local,
            &url("http://localhost:9000/")
        ));
        assert!(!is_allowed_authorization_server_url(
            &local,
            &url("http://10.0.0.1/")
        ));
    }

    #[test]
    fn a_root_resource_covers_its_origins_paths() {
        assert!(resource_identifiers_match(
            "https://v.example/mcp",
            "https://v.example/mcp"
        ));
        assert!(resource_identifiers_match(
            "https://v.example/mcp",
            "https://v.example/"
        ));
        assert!(resource_identifiers_match(
            "https://v.example/",
            "https://v.example"
        ));
        assert!(!resource_identifiers_match(
            "https://v.example/mcp",
            "https://v.example/other"
        ));
        assert!(!resource_identifiers_match(
            "https://v.example/mcp",
            "https://w.example/"
        ));
    }
}
