//! Following a vendor's redirect out of the connector's proxy.
//!
//! The connector passes a vendor's redirect on a proxied REST call through
//! untouched (status and `Location`, never followed): a file's contents are
//! often a pre-signed URL on another host (Microsoft Graph's `/content` is a
//! 302 to SharePoint or OneDrive's storage). When Macro calls an app's API
//! for its own use (an import, a download), it follows that redirect here,
//! and only here:
//!
//! - the grant's credentials never leave the connector: `Authorization`,
//!   `DPoP`, `Proxy-Authorization` and `Cookie` are dropped on every hop
//!   (reqwest itself drops only `Authorization` and `Cookie`, and only
//!   cross-host);
//! - at most [`MAX_HOPS`] hops, https only (any scheme only under
//!   [`AddressPolicy::AnyAddress`], a local stack's), and every hop through
//!   [`guarded_http`]'s resolver, so a `Location` naming a private address
//!   is refused;
//! - 303, and 301/302 after anything but `GET`/`HEAD`, continue as a `GET`
//!   without a body; 307/308 keep the method and body.

use crate::guarded_http::{self, AddressPolicy};
use bytes::Bytes;
use http::{HeaderMap, HeaderName, Method, StatusCode, header};
use http_body_util::BodyExt as _;
use rootcause::Report;
use std::time::Duration;
use url::Url;

#[cfg(test)]
mod test;

/// The most redirects one call follows.
pub(crate) const MAX_HOPS: usize = 5;

/// Headers that would carry a credential (the grant's, or the caller's) to
/// whatever host a redirect names.
const CREDENTIALS: [HeaderName; 4] = [
    header::AUTHORIZATION,
    header::PROXY_AUTHORIZATION,
    header::COOKIE,
    HeaderName::from_static("dpop"),
];

/// Why a redirect was not followed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum RedirectRefusal {
    /// More than [`MAX_HOPS`] redirects.
    #[error("the app redirected more than {MAX_HOPS} times")]
    TooManyHops,
    /// A `Location` that is not an https URL.
    #[error("the app redirected to a URL that is not https")]
    NotHttps,
    /// A `Location` that names an address the policy refuses.
    #[error("the app redirected to a non-public address")]
    NonPublic,
    /// A `Location` that is not a URL.
    #[error("the app redirected to something that is not a URL")]
    NotAUrl,
}

/// Follows vendor redirects for Macro's own API calls.
pub(crate) struct VendorRedirects {
    http: reqwest::Client,
    policy: AddressPolicy,
}

impl VendorRedirects {
    /// Redirects followed under `policy`.
    pub(crate) fn new(policy: AddressPolicy) -> Result<Self, Report> {
        let http = guarded_http::client_builder(policy)
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(60))
            .build()
            .map_err(Report::new)?;
        Ok(Self { http, policy })
    }

    /// The answer to `first`'s request once every redirect is followed:
    /// `first` itself when it is no redirect. `asked` is the app's URL the
    /// request was for, which a relative `Location` resolves against;
    /// `method`, `headers` and `body` are the request as the caller made it.
    #[tracing::instrument(name = "connector.follow_redirects", skip_all, fields(hops = tracing::field::Empty), err)]
    pub(crate) async fn follow(
        &self,
        asked: &Url,
        method: &Method,
        headers: &HeaderMap,
        body: &Bytes,
        first: http::Response<connector_client::Body>,
    ) -> Result<http::Response<connector_client::Body>, Report> {
        let mut response = first;
        let mut url = asked.clone();
        let mut method = method.clone();
        let mut body = Some(body.clone());
        let mut hops = 0;
        loop {
            let Some(location) = redirect_target(&response) else {
                tracing::Span::current().record("hops", hops);
                return Ok(response);
            };
            if hops == MAX_HOPS {
                return Err(Report::new(RedirectRefusal::TooManyHops).into_dynamic());
            }
            hops += 1;
            let next = url
                .join(&location)
                .map_err(|_| Report::new(RedirectRefusal::NotAUrl).into_dynamic())?;
            if next.scheme() != "https" && self.policy != AddressPolicy::AnyAddress {
                return Err(Report::new(RedirectRefusal::NotHttps).into_dynamic());
            }
            guarded_http::check_url(self.policy, &next)
                .map_err(|_| Report::new(RedirectRefusal::NonPublic).into_dynamic())?;

            let keeps_method = matches!(
                response.status(),
                StatusCode::TEMPORARY_REDIRECT | StatusCode::PERMANENT_REDIRECT
            ) || (response.status() != StatusCode::SEE_OTHER
                && matches!(method, Method::GET | Method::HEAD));
            if !keeps_method {
                if method != Method::HEAD {
                    method = Method::GET;
                }
                body = None;
            }
            let mut sent = headers.clone();
            for name in &CREDENTIALS {
                sent.remove(name);
            }
            sent.remove(header::HOST);
            sent.remove(header::CONTENT_LENGTH);
            if body.is_none() {
                sent.remove(header::CONTENT_TYPE);
            }
            let request = self
                .http
                .request(method.clone(), next.clone())
                .headers(sent)
                .body(body.clone().unwrap_or_default());
            let answer = request.send().await.map_err(|error| {
                let refused = error
                    .source_chain()
                    .any(|cause| cause.is::<guarded_http::RefusedAddress>());
                if refused {
                    Report::new(RedirectRefusal::NonPublic).into_dynamic()
                } else {
                    rootcause::report!("the app's redirect did not answer: {}", error.without_url())
                }
            })?;
            let answer: http::Response<reqwest::Body> = answer.into();
            let (parts, answer_body) = answer.into_parts();
            let answer_body: connector_client::Body = answer_body
                .map_err(|error| -> connector_client::BoxError { Box::new(error) })
                .boxed_unsync();
            response = http::Response::from_parts(parts, answer_body);
            url = next;
        }
    }
}

/// The `Location` a vendor's redirect names; `None` for any other answer
/// (including the connector's own errors, which carry `connector-error`).
fn redirect_target(response: &http::Response<connector_client::Body>) -> Option<String> {
    if !response.status().is_redirection() || response.status() == StatusCode::NOT_MODIFIED {
        return None;
    }
    if response
        .headers()
        .contains_key(connector_client::wire::ERROR_HEADER)
    {
        return None;
    }
    response
        .headers()
        .get(header::LOCATION)?
        .to_str()
        .ok()
        .map(str::to_owned)
}

/// Every error in `error`'s source chain, itself first.
trait SourceChain {
    fn source_chain(&self) -> impl Iterator<Item = &(dyn std::error::Error + 'static)>;
}

impl SourceChain for reqwest::Error {
    fn source_chain(&self) -> impl Iterator<Item = &(dyn std::error::Error + 'static)> {
        std::iter::successors(Some(self as &(dyn std::error::Error + 'static)), |error| {
            error.source()
        })
    }
}
