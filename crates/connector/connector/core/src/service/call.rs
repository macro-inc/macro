//! `Proxy::call`: the call pipeline, the same for every provider.
//!
//! load → route → fresh → sign → send → classify → audit. Every provider
//! difference is one of the spec's parts. Everything is decided from the
//! response head (and a small body of known length, when the classifier asks)
//! before the caller gets any of the body, and that is the only time a call
//! can be retried.
//!
//! A 401 means a dead grant only while nothing contradicts it: one that
//! survives a successful refresh is the provider refusing that request, and
//! goes back to the caller as the provider's answer. A connection is marked
//! `NeedsReauth` when the refresh itself says the grant is gone, or when a
//! provider with no refresher answers 401.

use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use http::HeaderMap;
use http::header::{AUTHORIZATION, CONNECTION, CONTENT_LENGTH, HOST};
use http_body_util::{BodyExt, Full};
use tracing::Instrument;
use url::Url;

use super::ConnectorService;
use super::refresh::{Why, due_at, still_valid};
use crate::conventions::with_issuing_client;
use crate::model::{
    AuditEntry, Body, BoxError, Caller, ConnectionId, ERROR_HEADER, Error, MacroUserId, Result,
    Status,
};
use crate::ports::inbound::Proxy;
use crate::provider::Verdict;

/// The most body bytes the core reads for a classifier.
pub(super) const MAX_PEEK: usize = 64 << 10;

/// Headers about one connection, not the message (RFC 9110 §7.6.1, plus the
/// legacy proxy ones). Removed both ways; each hop sets its own framing.
pub(super) const HOP_BY_HOP: [&str; 9] = [
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// Calls one attempt may make: the call, and one retry after a refresh.
const ATTEMPTS: usize = 2;

#[async_trait]
impl Proxy for ConnectorService {
    async fn call(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>> {
        self.call_as(&Caller::user(user.clone()), id, req).await
    }

    async fn call_as(
        &self,
        caller: &Caller,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>> {
        let span = tracing::info_span!(
            "connector.call",
            connection = %id.0,
            provider = tracing::field::Empty,
            method = %req.method(),
            host = tracing::field::Empty,
            status = tracing::field::Empty,
            attempts = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        let res = self
            .call_inner(caller, id, req)
            .instrument(span.clone())
            .await;
        let outcome = match &res {
            Ok(_) => "answered",
            Err(e) => super::error_kind(e),
        };
        span.record("outcome", outcome);
        res
    }
}

impl ConnectorService {
    async fn call_inner(
        &self,
        caller: &Caller,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>> {
        let span = tracing::Span::current();
        let user = &caller.user;

        // 0. Limits, before anything is read or opened: they also cap how
        //    often one caller makes the vault decrypt.
        self.limiter
            .take(user.as_ref(), &id.0, self.ports.clock.now())
            .inspect_err(|_| tracing::info!("connector.call_rate_limited"))?;

        // 1. Load: NotFound unless the connection is this user's.
        let row = self.ports.connections.get(user, id).await?;
        if row.connection.status == Status::NeedsReauth {
            return Err(Error::NeedsReauth(id.clone()));
        }
        span.record("provider", row.connection.provider.0.as_str());
        let config = with_issuing_client(&row.config, row.client.as_ref());
        let spec = self
            .catalog
            .get(&row.connection.provider, &config)
            .await
            .inspect_err(|e| {
                tracing::warn!(error = super::error_kind(e), "connector.spec_unavailable")
            })?;

        // 2. Route: a path under the base URL, or an absolute URL on an
        //    allowed host; never anywhere else.
        let (mut parts, body) = req.into_parts();
        refuse_dot_segments(parts.uri.path())?;
        let url = spec.endpoints.resolve(&config, &parts.uri)?;
        parts.uri = url
            .as_str()
            .parse()
            .map_err(|_| Error::Invalid("the resolved URL is not a valid URI".into()))?;
        span.record("host", url.host_str().unwrap_or_default());
        strip_request_headers(&mut parts.headers);
        let template = http::Request::from_parts(parts, body);

        // 3. Fresh: refresh early rather than wait for a 401.
        let mut credential = self.open_for_use(&row).await?;
        let mut version = row.version;
        let now = self.ports.clock.now();
        let due = row
            .expires_at
            .is_some_and(|t| due_at(t, row.issued_at, self.config.refresh_early_secs) <= now);
        if due && spec.refresher.is_some() {
            match self
                .refresh(&spec, &row, version, &credential, Why::Due)
                .await
            {
                Ok(fresh) => (credential, version) = (fresh.credential, fresh.version),
                // Can't refresh now (provider down, or a token with no
                // refresh token): it still works, so use it until it expires.
                Err(Error::Unavailable)
                    if still_valid(credential.expires_at(), self.ports.clock.now()) => {}
                Err(e) => return Err(e),
            }
        }

        // Whether a 401 has been answered with a good refresh.
        let mut renewed = false;
        for attempt in 1..=ATTEMPTS {
            span.record("attempts", attempt);
            // 4. Sign and send. The request body is `Bytes`, so a retry sends
            //    the same body. Returns when the response head arrives.
            let mut outgoing = clone_request(&template);
            spec.signer.sign(&credential, &config, &mut outgoing)?;
            let (mut head, body) = self.ports.http.stream(outgoing).await?.into_parts();
            strip_response_headers(&mut head.headers);
            span.record("status", head.status.as_u16());
            self.audit(caller, id, &row.connection.provider, &template, &url, &head)
                .await;

            // 5. Classify from the head; a small body of known length only if asked.
            let (seen, body) = read_if_small(spec.classify.peek(&head), &head, body).await?;
            match spec.classify.classify(&head, &seen) {
                Verdict::Fine => return Ok(http::Response::from_parts(head, body)),
                Verdict::Expired if attempt < ATTEMPTS && spec.refresher.is_some() => {
                    // Nothing reached the caller; dropping the body cancels it upstream.
                    drop(body);
                    let fresh = self
                        .refresh(&spec, &row, version, &credential, Why::Refused)
                        .await?;
                    (credential, version) = (fresh.credential, fresh.version);
                    renewed = true;
                }
                // A 401 again right after a good refresh: the provider
                // refuses this request (an MCP session's DELETE, an endpoint
                // the grant doesn't reach), not the grant, which just
                // renewed. Its answer goes to the caller; the connection's
                // status stays as it is.
                Verdict::Expired if renewed => {
                    tracing::info!("connector.refused_after_refresh");
                    return Ok(http::Response::from_parts(head, body));
                }
                Verdict::Expired | Verdict::Revoked => {
                    return Err(self.needs_reauth(user, id, version).await);
                }
                Verdict::MissingScope(needed) => return Err(Error::MissingScope { needed }),
                Verdict::RateLimited { retry_after_secs } => {
                    return Err(Error::RateLimited { retry_after_secs });
                }
            }
        }
        Err(Error::Unavailable)
    }

    /// One audit entry per request sent upstream: who (the user, and the
    /// agent, routine and token the caller's token names), which connection,
    /// where (host and path, never the query) and the provider's status.
    async fn audit(
        &self,
        caller: &Caller,
        id: &ConnectionId,
        provider: &crate::model::ProviderId,
        req: &http::Request<Bytes>,
        url: &Url,
        head: &http::response::Parts,
    ) {
        self.ports
            .audit
            .record(AuditEntry {
                at: self.ports.clock.now(),
                user: caller.user.clone(),
                connection: id.clone(),
                provider: provider.clone(),
                method: req.method().to_string(),
                host: url.host_str().unwrap_or_default().to_owned(),
                path: url.path().to_owned(),
                status: head.status.as_u16(),
                agent_id: caller.agent_id,
                routine_id: caller.routine_id,
                token_id: caller.token_id,
            })
            .await;
    }
}

/// Refuses `.` and `..` segments, raw or percent-encoded, and backslashes:
/// a URL parser would fold them away and move the request off its path.
/// `Endpoints` enforces the lock; this is a second line in the pipeline.
pub(super) fn refuse_dot_segments(path: &str) -> Result<()> {
    for segment in path.split('/') {
        let decoded = segment
            .replace("%2e", ".")
            .replace("%2E", ".")
            .replace("%5c", "\\")
            .replace("%5C", "\\");
        if decoded == "." || decoded == ".." || decoded.contains('\\') {
            return Err(Error::Invalid(
                "dot segments and backslashes are not allowed in a path".into(),
            ));
        }
    }
    Ok(())
}

/// The caller's request headers as they may go upstream: no `Authorization`
/// (the signer adds the provider's), no `Host` (the URL decides where it
/// goes), no hop-by-hop header and none the `Connection` header names.
pub(super) fn strip_request_headers(headers: &mut HeaderMap) {
    headers.remove(AUTHORIZATION);
    headers.remove(HOST);
    strip_hop_by_hop(headers);
}

/// The provider's response headers as they may go to the caller: no
/// hop-by-hop header, none `Connection` names, and no `connector-error` (a
/// provider can't pose as the service).
pub(super) fn strip_response_headers(headers: &mut HeaderMap) {
    headers.remove(ERROR_HEADER);
    strip_hop_by_hop(headers);
}

fn strip_hop_by_hop(headers: &mut HeaderMap) {
    let named: Vec<String> = headers
        .get_all(CONNECTION)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(|n| n.trim().to_ascii_lowercase())
        .filter(|n| !n.is_empty())
        .collect();
    for name in named {
        headers.remove(name.as_str());
    }
    for name in HOP_BY_HOP {
        headers.remove(name);
    }
}

fn clone_request(r: &http::Request<Bytes>) -> http::Request<Bytes> {
    let mut out = http::Request::new(r.body().clone());
    *out.method_mut() = r.method().clone();
    *out.uri_mut() = r.uri().clone();
    *out.version_mut() = r.version();
    *out.headers_mut() = r.headers().clone();
    out
}

/// Reads the body for `Classify` only when it wants up to `want` bytes and
/// the body's length is known to be at most that (and at most `MAX_PEEK`):
/// its `Content-Length`, else the body's exact size hint (a whole body held
/// in memory, or HTTP/2 without the header). The bytes are then handed on as
/// the body. Otherwise the body streams through unread and `classify` gets
/// an empty slice.
pub(super) async fn read_if_small(
    want: usize,
    head: &http::response::Parts,
    body: Body,
) -> Result<(Bytes, Body)> {
    let len = head
        .headers
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok()?.parse::<usize>().ok())
        .or_else(|| {
            http_body::Body::size_hint(&body)
                .exact()
                .and_then(|n| usize::try_from(n).ok())
        });
    match len {
        Some(len) if want > 0 && len <= want.min(MAX_PEEK) => {
            let mut body = body;
            let mut buf = BytesMut::with_capacity(len);
            while let Some(frame) = body.frame().await {
                let frame = frame.map_err(|_| Error::Unavailable)?;
                if let Ok(data) = frame.into_data() {
                    if buf.len() + data.len() > len {
                        return Err(Error::Unavailable);
                    }
                    buf.extend_from_slice(&data);
                }
            }
            let bytes = buf.freeze();
            let again = Full::new(bytes.clone())
                .map_err(|never| -> BoxError { match never {} })
                .boxed_unsync();
            Ok((bytes, again))
        }
        _ => Ok((Bytes::new(), body)),
    }
}

#[cfg(test)]
mod test;
