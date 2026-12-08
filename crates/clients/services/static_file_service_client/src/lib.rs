pub mod delete_file;
pub mod get_file;
pub mod put_file;
pub mod read_range;

#[cfg(test)]
mod test;

use reqwest::header::{HeaderMap, HeaderValue};
use reqwest::redirect::Policy;

pub static INTERNAL_ACCESS_HEADER: &str = "x-internal-auth-key";
/// Names the user an internal request acts for; the service records them as
/// the owner of files it reserves.
pub static INTERNAL_MACRO_USER_ID_HEADER: &str = "x-internal-macro-user-id";

const GUARDED_CLIENT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

#[derive(Clone)]
pub struct StaticFileServiceClient {
    url: String,
    client: reqwest::Client,
}

impl StaticFileServiceClient {
    pub fn new(internal_auth_key: String, url: String) -> Self {
        Self::from_builder(internal_auth_key, url, reqwest::Client::builder())
    }

    /// Build a credentialed client that sends requests directly to the
    /// configured origin with a finite request timeout and without following
    /// HTTP redirects or ambient proxies.
    pub fn try_new_without_redirects(
        internal_auth_key: String,
        url: String,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(
            !internal_auth_key.is_empty(),
            "internal auth key must not be empty"
        );
        Self::try_from_builder(
            internal_auth_key,
            url.trim_end_matches('/').to_owned(),
            reqwest::Client::builder()
                .redirect(Policy::none())
                .no_proxy()
                .timeout(GUARDED_CLIENT_TIMEOUT),
        )
    }

    /// For callers on a request path, which must not wait forever. Transfers of
    /// large files through this client can outlast a short timeout.
    pub fn with_timeout(
        internal_auth_key: String,
        url: String,
        timeout: std::time::Duration,
    ) -> Self {
        Self::from_builder(
            internal_auth_key,
            url,
            reqwest::Client::builder().timeout(timeout),
        )
    }

    fn from_builder(
        internal_auth_key: String,
        url: String,
        builder: reqwest::ClientBuilder,
    ) -> Self {
        Self::try_from_builder(internal_auth_key, url, builder)
            .expect("failed to build static file service client")
    }

    fn try_from_builder(
        internal_auth_key: String,
        url: String,
        builder: reqwest::ClientBuilder,
    ) -> anyhow::Result<Self> {
        let mut headers = HeaderMap::new();
        headers.insert(
            INTERNAL_ACCESS_HEADER,
            sensitive_auth_header(&internal_auth_key)?,
        );

        let client = builder
            .default_headers(headers)
            .build()
            .map_err(|_| anyhow::anyhow!("failed to initialize HTTP client"))?;

        Ok(Self { url, client })
    }
}

fn sensitive_auth_header(internal_auth_key: &str) -> anyhow::Result<HeaderValue> {
    let mut value = HeaderValue::from_str(internal_auth_key)
        .map_err(|_| anyhow::anyhow!("internal auth key must be a valid HTTP header value"))?;
    value.set_sensitive(true);
    Ok(value)
}
