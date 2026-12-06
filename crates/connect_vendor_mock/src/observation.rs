//! A recorded observation (`crates/connect_vendor_mock/observations/<app>/metadata.json`)
//! and the rewrite of its vendor URLs to the mock's origin.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use serde_json::Value;
use url::Url;

/// The repository root, from this crate's manifest. Paths in a profile
/// (`discovery.observed`) are relative to it.
pub(crate) fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// What the vendor's public endpoints answered when recorded.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Observation {
    /// `None` for an API connector, which has no MCP server.
    #[serde(default)]
    pub mcp_url: Option<String>,
    /// The challenge on an unauthenticated MCP `initialize`; empty when the
    /// vendor answered 200.
    #[serde(default)]
    pub www_authenticate: Option<String>,
    #[serde(default)]
    pub protected_resource: Option<Value>,
    pub authorization_server: Value,
}

impl Observation {
    /// Reads the file a profile's `discovery.observed` names.
    pub fn load(observed: &str) -> Result<Self, String> {
        let text = fs::read_to_string(repo_root().join(observed))
            .map_err(|error| format!("discovery.observed {observed}: {error}"))?;
        let observation: Self = serde_json::from_str(&text)
            .map_err(|error| format!("discovery.observed {observed}: {error}"))?;
        if !observation.authorization_server.is_object() {
            return Err(format!(
                "discovery.observed {observed}: authorization_server is not an object"
            ));
        }
        if observation
            .protected_resource
            .as_ref()
            .is_some_and(|document| !document.is_object())
        {
            return Err(format!(
                "discovery.observed {observed}: protected_resource is not an object"
            ));
        }
        Ok(observation)
    }

    /// A URL field of the authorization-server metadata.
    pub fn endpoint(&self, name: &str) -> Option<Url> {
        Url::parse(self.authorization_server.get(name)?.as_str()?).ok()
    }

    pub fn endpoint_path(&self, name: &str) -> Option<String> {
        self.endpoint(name).map(|url| url.path().to_owned())
    }

    pub fn mcp_path(&self) -> Option<String> {
        let url = Url::parse(self.mcp_url.as_deref()?).ok()?;
        Some(url.path().to_owned())
    }

    pub fn supports_cimd(&self) -> bool {
        self.authorization_server["client_id_metadata_document_supported"] == true
    }

    /// The `resource_metadata` URL the recorded challenge points at.
    pub fn resource_metadata(&self) -> Option<Url> {
        let header = self.www_authenticate.as_deref()?;
        let (_, rest) = header.split_once("resource_metadata=\"")?;
        let (url, _) = rest.split_once('"')?;
        Url::parse(url).ok()
    }

    /// Every origin the vendor serves its MCP and OAuth endpoints from. The
    /// mock is all of them at once.
    pub fn vendor_origins(&self) -> Vec<String> {
        let mut origins = BTreeSet::new();
        let mut add = |value: &Value| {
            let values = match value {
                Value::Array(values) => values.as_slice(),
                value => std::slice::from_ref(value),
            };
            for url in values.iter().filter_map(Value::as_str) {
                if let Some(origin) = origin_of(url) {
                    origins.insert(origin);
                }
            }
        };
        if let Some(mcp_url) = &self.mcp_url {
            add(&Value::String(mcp_url.clone()));
        }
        if let Some(url) = self.resource_metadata() {
            add(&Value::String(url.into()));
        }
        let documents = [
            self.protected_resource.as_ref(),
            Some(&self.authorization_server),
        ];
        for (key, value) in documents
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
            .flatten()
        {
            let names_endpoint = matches!(
                key.as_str(),
                "issuer" | "resource" | "resource_metadata" | "authorization_servers" | "jwks_uri"
            ) || key.ends_with("_endpoint");
            if names_endpoint {
                add(value);
            }
        }
        // Longest first, so one origin that is another's prefix can't shadow it.
        let mut origins: Vec<String> = origins.into_iter().collect();
        origins.sort_by_key(|origin| std::cmp::Reverse(origin.len()));
        origins
    }

    /// Error codes the vendor's recorded answers and docs mention, beside
    /// this observation: `token_error.json` and `docs.json`.
    pub fn error_codes(&self, observed: &str) -> BTreeSet<String> {
        let mut codes = BTreeSet::new();
        let Some(directory) = Path::new(observed).parent() else {
            return codes;
        };
        for file in ["token_error.json", "docs.json"] {
            let Ok(text) = fs::read_to_string(repo_root().join(directory).join(file)) else {
                continue;
            };
            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                collect_words(&value, &mut codes);
            }
        }
        codes
    }
}

/// What a key-only REST API answered at the read Connect checks a key with
/// (`crates/connect_vendor_mock/observations/<app>/api_key.json`).
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ApiKeyObservation {
    /// The registry's `api_key.check_url`.
    pub check_url: String,
    /// The answer to a key the vendor doesn't take, or to an OAuth token.
    pub refused: RecordedAnswer,
    /// The answer for a key that works.
    pub accepted: RecordedAnswer,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RecordedAnswer {
    pub status: u16,
    pub body: Value,
}

impl ApiKeyObservation {
    /// Reads the file a profile's `api_key.observed` names.
    pub fn load(observed: &str) -> Result<Self, String> {
        let fail = |error: String| format!("api_key.observed {observed}: {error}");
        let text = fs::read_to_string(repo_root().join(observed))
            .map_err(|error| fail(error.to_string()))?;
        let observation: Self =
            serde_json::from_str(&text).map_err(|error| fail(error.to_string()))?;
        if Url::parse(&observation.check_url).is_err() {
            return Err(fail("check_url is not a URL".to_owned()));
        }
        if !(400..=599).contains(&observation.refused.status) {
            return Err(fail(format!(
                "refused.status {} is not an error status",
                observation.refused.status
            )));
        }
        if !(200..=299).contains(&observation.accepted.status) {
            return Err(fail(format!(
                "accepted.status {} is not a success",
                observation.accepted.status
            )));
        }
        Ok(observation)
    }

    /// The check URL's path: what the mock serves.
    pub fn path(&self) -> String {
        Url::parse(&self.check_url)
            .map(|url| url.path().to_owned())
            .unwrap_or_default()
    }
}

fn origin_of(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.origin().ascii_serialization())
}

fn collect_words(value: &Value, words: &mut BTreeSet<String>) {
    match value {
        Value::String(text) => words.extend(
            text.split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                .filter(|word| !word.is_empty())
                .map(str::to_owned),
        ),
        Value::Array(values) => values.iter().for_each(|value| collect_words(value, words)),
        Value::Object(fields) => fields
            .values()
            .for_each(|value| collect_words(value, words)),
        _ => {}
    }
}

/// Replaces each vendor origin with the mock's, keeping paths and queries.
pub(crate) struct Rewriter {
    vendor_origins: Vec<String>,
    mock_origin: String,
}

impl Rewriter {
    pub fn new(observation: &Observation, mock_origin: &str) -> Self {
        Self {
            vendor_origins: observation.vendor_origins(),
            mock_origin: mock_origin.to_owned(),
        }
    }

    /// Rewrites vendor URLs anywhere in `text`: a bare URL or a header value.
    pub fn text(&self, text: &str) -> String {
        let mut rewritten = String::with_capacity(text.len());
        let mut rest = text;
        'scan: while let Some(next) = rest.chars().next() {
            for origin in &self.vendor_origins {
                if let Some(after) = rest.strip_prefix(origin.as_str())
                    && after.chars().next().is_none_or(ends_origin)
                {
                    rewritten.push_str(&self.mock_origin);
                    rest = after;
                    continue 'scan;
                }
            }
            rewritten.push(next);
            rest = &rest[next.len_utf8()..];
        }
        rewritten
    }

    pub fn json(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.text(text)),
            Value::Array(values) => values.iter().map(|value| self.json(value)).collect(),
            Value::Object(fields) => fields
                .iter()
                .map(|(key, value)| (key.clone(), self.json(value)))
                .collect(),
            other => other.clone(),
        }
    }
}

/// Whether `ch` can follow an origin in a URL, so `https://a.example` doesn't
/// match inside `https://a.example.org`.
fn ends_origin(ch: char) -> bool {
    matches!(ch, '/' | '?' | '#' | '"' | '\'' | ',' | ';') || ch.is_whitespace()
}

#[cfg(test)]
mod test {
    use serde_json::json;

    use super::{Observation, Rewriter};

    fn observation() -> Observation {
        serde_json::from_value(json!({
            "mcp_url": "https://mcp.acme.example/mcp",
            "www_authenticate": "Bearer realm=\"OAuth\", resource_metadata=\"https://mcp.acme.example/.well-known/oauth-protected-resource/mcp\"",
            "protected_resource": {
                "resource": "https://mcp.acme.example/mcp",
                "authorization_servers": ["https://auth.acme.example/tenant"],
                "resource_documentation": "https://docs.acme.example/mcp"
            },
            "authorization_server": {
                "issuer": "https://auth.acme.example/tenant",
                "authorization_endpoint": "https://acme.example/oauth/authorize",
                "token_endpoint": "https://api.acme.example:8443/oauth/token/",
                "service_documentation": "https://docs.acme.example/oauth"
            }
        }))
        .unwrap()
    }

    #[test]
    fn vendor_origins_come_from_endpoints_not_documentation_links() {
        let mut origins = observation().vendor_origins();
        origins.sort();
        assert_eq!(
            origins,
            [
                "https://acme.example",
                "https://api.acme.example:8443",
                "https://auth.acme.example",
                "https://mcp.acme.example",
            ]
        );
    }

    #[test]
    fn rewriting_keeps_paths_and_leaves_other_hosts_alone() {
        let rewriter = Rewriter::new(&observation(), "http://127.0.0.1:4000");
        let rewritten = rewriter.json(&observation().authorization_server);
        assert_eq!(
            rewritten,
            json!({
                "issuer": "http://127.0.0.1:4000/tenant",
                "authorization_endpoint": "http://127.0.0.1:4000/oauth/authorize",
                "token_endpoint": "http://127.0.0.1:4000/oauth/token/",
                "service_documentation": "https://docs.acme.example/oauth"
            })
        );
        assert_eq!(
            rewriter.text("https://acme.example"),
            "http://127.0.0.1:4000"
        );
        assert_eq!(
            rewriter.text("https://acme.example.org/x"),
            "https://acme.example.org/x"
        );
    }

    #[test]
    fn rewriting_reaches_inside_a_challenge_header() {
        let observation = observation();
        let rewriter = Rewriter::new(&observation, "http://127.0.0.1:4000");
        assert_eq!(
            rewriter.text(observation.www_authenticate.as_deref().unwrap()),
            "Bearer realm=\"OAuth\", resource_metadata=\"http://127.0.0.1:4000/.well-known/oauth-protected-resource/mcp\""
        );
    }
}
