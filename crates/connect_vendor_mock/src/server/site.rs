//! Where the mock serves what: the vendor's paths, on the mock's origin.

use std::collections::HashMap;

use serde_json::Value;

use crate::{
    Profile,
    observation::{Observation, Rewriter},
};

const PROTECTED_RESOURCE: &str = "oauth-protected-resource";
const AUTHORIZATION_SERVER: &str = "oauth-authorization-server";
const OPENID_CONFIGURATION: &str = "openid-configuration";

/// Where revocation is served when the vendor's metadata names no endpoint.
const DEFAULT_REVOCATION_PATH: &str = "/revoke";
pub(crate) const MOCK_TENANT: &str = "mock-tenant";

pub(crate) enum Route<'a> {
    Document(&'a Value),
    Authorize,
    Token,
    Register,
    Revoke,
    Mcp,
    BareMcp,
    Drive,
    ApiKey,
    NotFound,
}

pub(crate) struct Site {
    pub origin: String,
    /// The MCP endpoint, or the origin for an API connector.
    pub mcp_url: String,
    mcp_path: Option<String>,
    bare_mcp_path: Option<String>,
    pub connection_url: Option<String>,
    /// The recorded challenge for an unauthenticated request, pointing at
    /// the mock's protected-resource metadata.
    pub challenge: Option<String>,
    /// Metadata documents by the well-known path each is served at.
    documents: HashMap<String, Value>,
    pub authorization_url: String,
    pub token_url: String,
    pub revocation_url: String,
    authorize_path: String,
    token_path: String,
    revocation_path: String,
    registration_path: Option<String>,
    /// Sent as `iss` on authorization responses when the metadata says so
    /// (RFC 9207).
    pub response_issuer: Option<String>,
    /// `code_challenge_methods_supported`, as advertised.
    pub pkce_methods: Vec<String>,
    api_only: bool,
    /// A key-only REST API's check read, on the same origin.
    api_key_path: Option<String>,
    rewriter: Rewriter,
}

impl Site {
    pub fn new(
        profile: &Profile,
        observation: &Observation,
        api_key_path: Option<String>,
        origin: &str,
    ) -> Self {
        let rewriter = Rewriter::new(observation, origin);
        let server = rewriter.json(&observation.authorization_server);
        let api_only = profile.discovery.api_only;
        let bare_mcp_path = observation.mcp_path().filter(|_| !api_only);
        let mcp_path = bare_mcp_path.as_ref().map(|path| {
            if profile.discovery.tenant_addressed {
                format!("/{MOCK_TENANT}{path}")
            } else {
                path.clone()
            }
        });
        let connection_url = profile
            .discovery
            .connection_id
            .as_ref()
            .map(|id| format!("{origin}{}/{id}", mcp_path.as_deref().unwrap_or_default()));

        let endpoint = |name: &str| {
            observation
                .endpoint_path(name)
                .map(|path| (path, server[name].as_str().unwrap_or_default().to_owned()))
        };
        let (authorize_path, authorization_url) = endpoint("authorization_endpoint")
            .expect("a loaded profile's observation has an authorization_endpoint");
        let (token_path, token_url) = endpoint("token_endpoint")
            .expect("a loaded profile's observation has a token_endpoint");
        let (revocation_path, revocation_url) =
            endpoint("revocation_endpoint").unwrap_or_else(|| {
                (
                    DEFAULT_REVOCATION_PATH.to_owned(),
                    format!("{origin}{DEFAULT_REVOCATION_PATH}"),
                )
            });

        let mut documents = HashMap::new();
        if let Some(resource) = observation
            .protected_resource
            .as_ref()
            .filter(|_| !api_only)
        {
            let resource = rewriter.json(resource);
            // The vendor's own path when its challenge names one; otherwise
            // both places RFC 9728 has a client look: under the resource's
            // path, and at the root.
            let paths = match observation.resource_metadata() {
                Some(url) => vec![url.path().to_owned()],
                None => vec![
                    format!(
                        "/.well-known/{PROTECTED_RESOURCE}{}",
                        mcp_path
                            .as_deref()
                            .unwrap_or_default()
                            .trim_end_matches('/')
                    ),
                    format!("/.well-known/{PROTECTED_RESOURCE}"),
                ],
            };
            for path in paths {
                documents.insert(path, resource.clone());
            }
            if profile.discovery.tenant_addressed {
                let mut tenant_resource = resource.clone();
                tenant_resource["resource"] = serde_json::json!(format!(
                    "{origin}{}",
                    mcp_path.as_deref().unwrap_or_default()
                ));
                documents.insert(
                    format!(
                        "/.well-known/{PROTECTED_RESOURCE}{}",
                        mcp_path.as_deref().unwrap_or_default()
                    ),
                    tenant_resource.clone(),
                );
                if let (Some(id), Some(connection_url)) =
                    (&profile.discovery.connection_id, &connection_url)
                {
                    tenant_resource["resource"] = serde_json::json!(connection_url);
                    documents.insert(
                        format!(
                            "/.well-known/{PROTECTED_RESOURCE}{}/{}",
                            mcp_path.as_deref().unwrap_or_default(),
                            id
                        ),
                        tenant_resource,
                    );
                }
            }
        }
        let issuer_path = observation.endpoint_path("issuer").unwrap_or_default();
        let mut server_paths = well_known(AUTHORIZATION_SERVER, &issuer_path);
        if observation.protected_resource.is_none() {
            // Without resource metadata a client derives the paths from the
            // MCP URL (the MCP authorization spec of 2025-03-26).
            server_paths.extend(well_known(
                AUTHORIZATION_SERVER,
                mcp_path.as_deref().unwrap_or_default(),
            ));
            server_paths.push(format!("/.well-known/{AUTHORIZATION_SERVER}"));
        }
        // `subject_types_supported` is required of OpenID Provider metadata
        // and absent from RFC 8414: the observation came from there.
        if server.get("subject_types_supported").is_some() {
            server_paths.extend(well_known(OPENID_CONFIGURATION, &issuer_path));
        }
        for path in server_paths {
            documents.insert(path, server.clone());
        }

        let advertises_iss = server["authorization_response_iss_parameter_supported"] == true;
        Self {
            origin: origin.to_owned(),
            mcp_url: match (&observation.mcp_url, &mcp_path) {
                (_, Some(path)) if profile.discovery.tenant_addressed => {
                    format!("{origin}{path}")
                }
                (Some(mcp_url), _) if !api_only => rewriter.text(mcp_url),
                _ => origin.to_owned(),
            },
            mcp_path,
            bare_mcp_path,
            connection_url,
            challenge: observation
                .www_authenticate
                .as_deref()
                .filter(|challenge| !challenge.is_empty())
                .map(|challenge| rewriter.text(challenge)),
            documents,
            authorization_url,
            token_url,
            revocation_url,
            authorize_path,
            token_path,
            revocation_path,
            registration_path: observation.endpoint_path("registration_endpoint"),
            response_issuer: server["issuer"]
                .as_str()
                .filter(|_| advertises_iss)
                .map(str::to_owned),
            pkce_methods: server["code_challenge_methods_supported"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|method| method.as_str().map(str::to_owned))
                .collect(),
            api_only,
            api_key_path,
            rewriter,
        }
    }

    /// Which endpoint a path is. Linear and Notion revoke at the token
    /// endpoint; the caller tells the two requests apart by their bodies.
    pub fn route(&self, path: &str) -> Route<'_> {
        if let Some(document) = self.documents.get(path) {
            Route::Document(document)
        } else if path == self.token_path {
            Route::Token
        } else if path == self.authorize_path {
            Route::Authorize
        } else if self.registration_path.as_deref() == Some(path) {
            Route::Register
        } else if path == self.revocation_path {
            Route::Revoke
        } else if self.mcp_path.as_deref() == Some(path) {
            if self.connection_url.is_some() {
                Route::BareMcp
            } else {
                Route::Mcp
            }
        } else if self
            .connection_url
            .as_ref()
            .is_some_and(|url| url == &format!("{}{}", self.origin, path))
        {
            Route::Mcp
        } else if self.bare_mcp_path.as_deref() == Some(path) && self.connection_url.is_some() {
            Route::BareMcp
        } else if self.api_key_path.as_deref() == Some(path) {
            Route::ApiKey
        } else if self.api_only {
            Route::Drive
        } else {
            Route::NotFound
        }
    }

    pub fn revokes_at_token_endpoint(&self) -> bool {
        self.revocation_path == self.token_path
    }

    pub fn is_authorization_endpoint(&self, url: &url::Url) -> bool {
        url.origin().ascii_serialization() == self.origin && url.path() == self.authorize_path
    }

    /// A header value from the profile, with vendor URLs on the mock.
    pub fn rewrite(&self, text: &str) -> String {
        self.rewriter.text(text)
    }
}

/// The RFC 8414 section 3.1 path for `issuer_path`, and the appended form
/// OpenID Connect and some vendors use instead.
fn well_known(document: &str, issuer_path: &str) -> Vec<String> {
    let issuer_path = issuer_path.trim_end_matches('/');
    let inserted = format!("/.well-known/{document}{issuer_path}");
    if issuer_path.is_empty() {
        return vec![inserted];
    }
    vec![inserted, format!("{issuer_path}/.well-known/{document}")]
}

#[cfg(test)]
mod test {
    use super::{Route, Site, well_known};
    use crate::{load_profile, observation::Observation, profiles_dir};

    #[test]
    fn well_known_paths_insert_and_append_the_issuer_path() {
        assert_eq!(
            well_known("oauth-authorization-server", "/"),
            ["/.well-known/oauth-authorization-server"]
        );
        assert_eq!(
            well_known("openid-configuration", "/tenant/"),
            [
                "/.well-known/openid-configuration/tenant",
                "/tenant/.well-known/openid-configuration"
            ]
        );
    }

    #[test]
    fn tenant_connection_has_its_own_resource_and_mcp_route() {
        let profile = load_profile(&profiles_dir().join("zendesk.toml")).unwrap();
        let observed = Observation::load(&profile.discovery.observed).unwrap();
        let origin = "http://127.0.0.1:12345";
        let site = Site::new(&profile, &observed, None, origin);
        let connection = site.connection_url.as_ref().unwrap();
        assert_eq!(
            connection,
            &format!("{origin}/mock-tenant/mcp/01M76TVG5Z88BAPP8TJFE9XEKM")
        );
        assert!(matches!(site.route("/mock-tenant/mcp"), Route::BareMcp));
        assert!(matches!(
            site.route("/mock-tenant/mcp/01M76TVG5Z88BAPP8TJFE9XEKM"),
            Route::Mcp
        ));
        let resource = site
            .documents
            .get("/.well-known/oauth-protected-resource/mock-tenant/mcp/01M76TVG5Z88BAPP8TJFE9XEKM")
            .unwrap();
        assert_eq!(resource["resource"].as_str(), Some(connection.as_str()));
        assert_eq!(
            resource["authorization_servers"][0],
            format!("{origin}/mcp/oauth")
        );
    }
}
