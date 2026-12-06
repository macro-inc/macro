//! Connect's local vendor stack, selected by `CONNECT_VENDOR_MOCKS`.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
};

use connect_platform::ConfigError;
use connect_registry::{ApiKeyAuth, ApiOAuth, App, ClientRegistration, Status};
use connect_vendor_mock::manifest::{Manifest, OWN_CLIENT_ID, OWN_CLIENT_SECRET};
use url::{Host, Url};

use crate::config::uses_own_app;
use connect_api_connectors::outbound::{
    autodesk::AutodeskApi,
    google_drive::GoogleDriveApi,
    google_rest::{GoogleApis, GoogleBaseUrls},
    highlevel::HighLevelApi,
    slack::SlackApi,
};
use connect_connections::domain::oauth::Client;

pub struct VendorMocks {
    manifest: Manifest,
    origins: HashMap<String, Url>,
}

impl VendorMocks {
    pub(crate) fn load(path: &Path) -> Result<Self, ConfigError> {
        let json = fs::read_to_string(path).map_err(|_| invalid())?;
        let manifest = serde_json::from_str(&json).map_err(|_| invalid())?;
        Self::from_manifest(manifest)
    }

    fn from_manifest(manifest: Manifest) -> Result<Self, ConfigError> {
        let mut origins = HashMap::new();
        for (id, app) in &manifest.apps {
            let origin = loopback_url(&app.origin)?;
            for address in [
                &app.mcp_url,
                &app.authorization_url,
                &app.token_url,
                &app.revocation_url,
                &app.control,
            ] {
                loopback_url(address)?;
            }
            origins.insert(id.clone(), origin);
        }
        Ok(Self { manifest, origins })
    }

    pub(crate) fn apps(&self, apps: &'static [App]) -> &'static [App] {
        let known: HashSet<&str> = apps.iter().map(|app| app.id.as_str()).collect();
        for id in self
            .manifest
            .apps
            .keys()
            .filter(|id| !known.contains(id.as_str()))
        {
            tracing::warn!(app = %id, "vendor mock has no registry app");
        }
        let served = apps
            .iter()
            .filter_map(|entry| {
                let mocked = self.manifest.apps.get(entry.id.as_str())?;
                let mut app = entry.clone();
                app.status = Status::Live;
                if !mocked.api_only {
                    app.mcp_url = if app.tenant.is_some() {
                        mocked.mcp_url.replace("/mock-tenant/", "/{tenant}/")
                    } else {
                        mocked.mcp_url.clone()
                    };
                }
                // A site picked from a list (Datadog's): the mock's is the one.
                if let Some(tenant) = app
                    .tenant
                    .as_mut()
                    .filter(|tenant| !tenant.choices.is_empty())
                {
                    tenant.choices = vec![connect_registry::TenantChoice {
                        value: "mock-tenant".into(),
                        label: "Mock".into(),
                        settings_url: None,
                    }];
                    tenant.legacy = tenant.legacy.as_ref().map(|_| "mock-tenant".into());
                }
                app.revocation_url = entry
                    .revocation_url
                    .as_ref()
                    .map(|_| mocked.revocation_url.clone());
                // The mock speaks RFC 7009, whatever the vendor's own style.
                app.revocation = connect_registry::Revocation::Rfc7009;
                // A key-only API's check read is on the mock's origin, at
                // the vendor's path.
                app.api_key = entry.api_key.as_ref().map(|api_key| ApiKeyAuth {
                    check_url: on_origin(&mocked.origin, &api_key.check_url),
                    ..api_key.clone()
                });
                // MCP consents use the mock authorization server alone. A regular
                // API OAuth flow would reach a vendor the mock has not recorded.
                app.api = entry
                    .api
                    .as_ref()
                    .filter(|_| mocked.api_only)
                    .map(|api| ApiOAuth {
                        authorization_url: mocked.authorization_url.clone(),
                        token_url: mocked.token_url.clone(),
                        // The mock revokes at the app's one endpoint.
                        revocation_url: None,
                        revocation: connect_registry::Revocation::Token,
                        ..api.clone()
                    });
                Some(app)
            })
            .collect::<Vec<_>>();
        Vec::leak(served)
    }

    pub(crate) fn own_apps(&self, apps: &[App]) -> HashMap<String, Client> {
        apps.iter()
            .filter(|app| uses_own_app(app))
            .map(|app| {
                (
                    app.id.as_str().to_owned(),
                    Client {
                        id: OWN_CLIENT_ID.to_owned(),
                        secret: Some(OWN_CLIENT_SECRET.to_owned().into()),
                        kind: ClientRegistration::OwnApp,
                    },
                )
            })
            .collect()
    }

    pub(crate) fn api_clients(
        &self,
    ) -> Result<
        (
            GoogleDriveApi,
            GoogleApis,
            SlackApi,
            AutodeskApi,
            HighLevelApi,
        ),
        reqwest::Error,
    > {
        let origin = |id: &str| self.origins.get(id).cloned();
        let drive = match origin("google_drive") {
            Some(base) => GoogleDriveApi::with_base_url(base)?,
            None => GoogleDriveApi::new()?,
        };
        let google = GoogleApis::with_bases(GoogleBaseUrls {
            tasks: origin("google_tasks"),
            meet: origin("google_meet"),
            forms: origin("google_forms"),
            // This Drive client serves only Forms' `list_forms`, and the
            // token it carries is the Forms mock's, so it goes there.
            drive: origin("google_forms"),
            youtube: origin("youtube"),
            youtube_analytics: origin("youtube"),
        })?;
        let slack = match origin("slack") {
            Some(base) => SlackApi::with_base_url(base)?,
            None => SlackApi::new()?,
        };
        let autodesk = match origin("autodesk") {
            Some(base) => AutodeskApi::with_base_url(base)?,
            None => AutodeskApi::new()?,
        };
        let highlevel = match origin("highlevel") {
            Some(base) => HighLevelApi::with_base_url(base)?,
            None => HighLevelApi::new()?,
        };
        Ok((drive, google, slack, autodesk, highlevel))
    }
}

/// `url`'s path and query on `origin`: a vendor URL the mock serves.
pub(crate) fn on_origin(origin: &str, url: &str) -> String {
    let Ok(url) = Url::parse(url) else {
        return origin.to_owned();
    };
    let query = url
        .query()
        .map(|query| format!("?{query}"))
        .unwrap_or_default();
    format!("{}{}{query}", origin.trim_end_matches('/'), url.path())
}

fn invalid() -> ConfigError {
    ConfigError::Invalid("CONNECT_VENDOR_MOCKS")
}

pub(crate) fn loopback_url(text: &str) -> Result<Url, ConfigError> {
    let url = Url::parse(text).map_err(|_| invalid())?;
    if url.scheme() != "http" || !loopback_host(&url) {
        return Err(invalid());
    }
    Ok(url)
}

pub(crate) fn loopback_host(url: &Url) -> bool {
    matches!(
        url.host(),
        Some(Host::Domain("localhost"))
            | Some(Host::Ipv4(std::net::Ipv4Addr::LOCALHOST))
            | Some(Host::Ipv6(std::net::Ipv6Addr::LOCALHOST))
    )
}

#[cfg(test)]
mod test;
