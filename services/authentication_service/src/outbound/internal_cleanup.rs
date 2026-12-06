//! One internal `{base}/internal/{resource}/user/{id}` route of another
//! service, called with the fleet-wide internal key: how this service has
//! another make (`PUT`) or clean up (`DELETE`) what it holds for a user.

use std::time::Duration;

use macro_authorization_inbound::INTERNAL_API_KEY_HEADER;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, prelude::ResultExt};

/// Asks one service to make or delete what it holds for a user.
#[derive(Clone)]
pub(crate) struct InternalCleanup {
    client: reqwest::Client,
    /// Up to the user id, without the trailing slash.
    route: String,
    internal_key: String,
    /// Names the service in errors.
    service: &'static str,
}

impl InternalCleanup {
    /// The route `{base_url}/internal/{resource}/user/{id}` of `service`,
    /// waiting at most `timeout` for its answer.
    pub(crate) fn new(
        service: &'static str,
        base_url: &str,
        resource: &str,
        internal_key: String,
        timeout: Duration,
    ) -> Result<Self, Report> {
        Ok(Self {
            client: reqwest::Client::builder()
                .timeout(timeout)
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            route: format!(
                "{}/internal/{resource}/user",
                base_url.trim_end_matches('/')
            ),
            internal_key,
            service,
        })
    }

    /// Delete what the service holds for `user`; anything but `204` fails.
    pub(crate) async fn delete(&self, user: &MacroUserIdStr<'_>) -> Result<(), Report> {
        self.call(reqwest::Method::DELETE, user).await
    }

    /// Ask the service to make the user's resource; `204` once it exists.
    pub(crate) async fn put(&self, user: &MacroUserIdStr<'_>) -> Result<(), Report> {
        self.call(reqwest::Method::PUT, user).await
    }

    async fn call(&self, method: reqwest::Method, user: &MacroUserIdStr<'_>) -> Result<(), Report> {
        let url = format!("{}/{}", self.route, urlencoding::encode(user.as_ref()));
        let mut trace_headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut trace_headers);
        let response = self
            .client
            .request(method, url)
            .headers(trace_headers)
            .header(INTERNAL_API_KEY_HEADER, &self.internal_key)
            .send()
            .await
            // The URL carries the user id, an email: keep it out of the
            // error, which is logged.
            .map_err(reqwest::Error::without_url)
            .context_with(|| format!("{} unreachable", self.service))?;

        let status = response.status();
        if status != reqwest::StatusCode::NO_CONTENT {
            return Err(
                rootcause::report!("{} did not complete the request", self.service)
                    .attach(format!("status: {status}")),
            );
        }
        Ok(())
    }
}
