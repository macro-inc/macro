//! The URLs Connect gives vendors and customers: callbacks, CIMD documents,
//! redirect URIs and the customer's return URL.

use connect_registry::{App, ClientRegistration, OrgAllowlist};
use url::Url;
use uuid::Uuid;

use connect_core::domain::Error;

use super::{OAuthService, grants::base_app_id};

/// A customer's OAuth client partition: the first 16 bytes of
/// SHA-256(`connect-oauth-client:` + customer id), lowercase hex. It names
/// the customer's own CIMD document and DCR callback at an app with a
/// client per customer, without saying who the customer is.
pub fn client_partition(customer_id: Uuid) -> String {
    use sha2::{Digest as _, Sha256};
    Sha256::digest(format!("connect-oauth-client:{customer_id}").as_bytes())
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Whether `value` can be a [`client_partition`]: 32 lowercase hex digits.
pub fn is_client_partition(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// The customer's redirect URL with the outcome: `status`, `app_id`, and on
/// failure a `reason`.
pub(super) fn return_url(
    redirect_url: &str,
    app_id: &str,
    failure: Option<&str>,
) -> Result<String, Error> {
    let mut redirect = Url::parse(redirect_url).map_err(|_| Error::InvalidState)?;
    redirect
        .query_pairs_mut()
        .append_pair(
            "status",
            if failure.is_some() {
                "error"
            } else {
                "connected"
            },
        )
        .append_pair("app_id", base_app_id(app_id));
    if let Some(reason) = failure {
        redirect.query_pairs_mut().append_pair("reason", reason);
    }
    Ok(redirect.to_string())
}

impl OAuthService {
    pub(super) fn route_url(&self, path: &str) -> String {
        let mut url = self.public_url.clone();
        url.set_path(&format!(
            "{}{path}",
            self.public_url.path().trim_end_matches('/')
        ));
        url.to_string()
    }

    /// The OAuth callback a consent to `app_id` returns to: this host's, or
    /// the legacy host's for an app its vendor knows there.
    pub fn callback_url(&self, app_id: &str) -> String {
        match &self.legacy_host {
            Some(legacy) if legacy.callback_apps.iter().any(|id| id == app_id) => {
                let mut url = legacy.url.clone();
                url.set_path("/v1/oauth/callback");
                url.to_string()
            }
            _ => self.route_url("/v1/oauth/callback"),
        }
    }

    /// What an org's admin adds at the vendor for this deployment.
    pub fn allowlist_url(&self, kind: OrgAllowlist) -> String {
        match kind {
            OrgAllowlist::Callback => self.route_url("/v1/oauth/callback"),
            OrgAllowlist::Host => format!("{}/**", self.public_url.origin().ascii_serialization()),
        }
    }

    /// Connect's own CIMD document, its client id at CIMD vendors.
    pub fn client_metadata_url(&self) -> String {
        self.route_url("/v1/oauth/client-metadata.json")
    }

    /// The redirect URI a consent to `app` through a `kind` client sends, and
    /// its code exchange repeats. A DCR client of an app with a client per
    /// customer has the customer's own callback, so it is the customer's own
    /// client (DCR clients are kept per issuer and callback).
    pub fn redirect_uri(&self, app: &App, customer_id: Uuid, kind: ClientRegistration) -> String {
        let legacy = self
            .legacy_host
            .as_ref()
            .is_some_and(|legacy| legacy.callback_apps.iter().any(|id| id == app.id.as_str()));
        if kind == ClientRegistration::Dcr && app.client_per_customer() && !legacy {
            self.route_url(&format!(
                "/v1/oauth/callback/{}",
                client_partition(customer_id)
            ))
        } else {
            self.callback_url(app.id.as_str())
        }
    }

    /// The CIMD client id a consent to `app` for this customer names: the
    /// customer's own metadata document where the app has a client per customer,
    /// else the deployment's one.
    pub(super) fn cimd_client_id(&self, app: &App, customer_id: Uuid) -> String {
        if app.client_per_customer() {
            self.route_url(&format!(
                "/v1/oauth/clients/{}/client-metadata.json",
                client_partition(customer_id)
            ))
        } else {
            self.client_metadata_url()
        }
    }

    /// A customer's metadata document URL ([`client_partition`]) for the
    /// host it's fetched from, as [`client_metadata_url_for_host`](Self::client_metadata_url_for_host).
    pub fn partition_metadata_url_for_host(&self, host: Option<&str>, partition: &str) -> String {
        let path = format!("/v1/oauth/clients/{partition}/client-metadata.json");
        match &self.legacy_host {
            Some(legacy) if host.is_some() && legacy.url.host_str() == host => {
                let mut url = legacy.url.clone();
                url.set_path(&path);
                url.to_string()
            }
            _ => self.route_url(&path),
        }
    }

    /// The metadata document's own URL for the host it's fetched from. CIMD
    /// requires the two to match, and old grants name the old host's URL.
    pub fn client_metadata_url_for_host(&self, host: Option<&str>) -> String {
        match &self.legacy_host {
            Some(legacy) if host.is_some() && legacy.url.host_str() == host => {
                let mut url = legacy.url.clone();
                url.set_path("/v1/oauth/client-metadata.json");
                url.to_string()
            }
            _ => self.client_metadata_url(),
        }
    }
}
