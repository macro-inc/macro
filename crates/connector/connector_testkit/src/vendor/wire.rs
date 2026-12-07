//! HTTP plumbing shared by the vendor's endpoints: answers, forms, auth
//! headers, PKCE, timestamps and streamed bodies.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use bytes::Bytes;
use connector_core::model::{Body, BoxError};
use futures::stream;
use http::Response;
use http::header::{CONTENT_LENGTH, CONTENT_TYPE, HeaderName, HeaderValue};
use http_body::Frame;
use http_body_util::{BodyExt, Full, StreamBody};
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::{Host, Url};

use super::{Seen, StreamMode};

/// The content type every token, revocation and client-credentials request
/// must carry.
pub(super) const FORM: &str = "application/x-www-form-urlencoded";
/// JSON, as every answer is typed.
pub(super) const JSON: &str = "application/json";

/// An answer with `body` and extra headers.
pub(super) fn answer(
    status: u16,
    headers: &[(&str, String)],
    content_type: &str,
    body: Bytes,
) -> Response<Bytes> {
    // Like a real server, a whole answer says how long it is: the service
    // reads a small body for a classify hook (Slack's `ok: false`, Google's
    // 403 rate limit) only when `Content-Length` says it fits.
    let length = HeaderValue::from(body.len());
    let mut res = Response::new(body);
    *res.status_mut() = http::StatusCode::from_u16(status).unwrap_or(http::StatusCode::OK);
    res.headers_mut().insert(CONTENT_LENGTH, length);
    if let Ok(v) = HeaderValue::from_str(content_type) {
        res.headers_mut().insert(CONTENT_TYPE, v);
    }
    for (name, value) in headers {
        if let (Ok(n), Ok(v)) = (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            res.headers_mut().append(n, v);
        }
    }
    res
}

/// A JSON answer.
pub(super) fn json(status: u16, body: &Value) -> Response<Bytes> {
    json_with(status, &[], body)
}

/// A JSON answer with extra headers.
pub(super) fn json_with(status: u16, headers: &[(&str, String)], body: &Value) -> Response<Bytes> {
    answer(status, headers, JSON, Bytes::from(body.to_string()))
}

/// A plain-text answer.
pub(super) fn text(status: u16, body: &str) -> Response<Bytes> {
    answer(status, &[], "text/plain", Bytes::from(body.to_owned()))
}

/// The first value of header `name`, if it is text.
pub(super) fn header<'a>(seen: &'a Seen, name: &str) -> Option<&'a str> {
    seen.headers.get(name).and_then(|v| v.to_str().ok())
}

/// Whether the request's content type is `want` (parameters ignored).
pub(super) fn content_type_is(seen: &Seen, want: &str) -> bool {
    header(seen, CONTENT_TYPE.as_str())
        .and_then(|v| v.split(';').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case(want))
}

/// Pairs from a query string or form body, refusing a name given twice
/// (RFC 6749 §3.1: parameters must not repeat).
pub(super) fn pairs(text: &[u8]) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for (k, v) in url::form_urlencoded::parse(text) {
        if out.insert(k.to_string(), v.into_owned()).is_some() {
            return Err(format!("`{k}` given twice"));
        }
    }
    Ok(out)
}

/// The query of `url` as pairs.
pub(super) fn query(url: &Url) -> Result<BTreeMap<String, String>, String> {
    pairs(url.query().unwrap_or_default().as_bytes())
}

/// `Authorization: Bearer <token>`.
pub(super) fn bearer(seen: &Seen) -> Option<&str> {
    let value = header(seen, "authorization")?;
    let (scheme, token) = value.split_once(' ')?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then(|| token.trim())
        .filter(|t| !t.is_empty())
}

/// `Authorization: Basic <base64(user:pass)>`, as sent.
pub(super) fn basic(seen: &Seen) -> Option<(String, String)> {
    let value = header(seen, "authorization")?;
    let (scheme, encoded) = value.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("basic") {
        return None;
    }
    let decoded = STANDARD.decode(encoded.trim()).ok()?;
    let text = String::from_utf8(decoded).ok()?;
    let (user, pass) = text.split_once(':')?;
    Some((user.to_owned(), pass.to_owned()))
}

/// A Basic header's client ID and secret, each form-decoded as RFC 6749
/// §2.3.1 asks (a no-op for IDs and canaries, which need no escaping).
pub(super) fn basic_client(seen: &Seen) -> Option<(String, String)> {
    let (id, secret) = basic(seen)?;
    let decode = |s: &str| {
        url::form_urlencoded::parse(format!("x={s}").as_bytes())
            .next()
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default()
    };
    Some((decode(&id), decode(&secret)))
}

/// The S256 code challenge for `verifier` (RFC 7636 §4.2).
pub(super) fn s256(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Whether `v` is a valid PKCE verifier or challenge: 43 to 128 unreserved characters.
pub(super) fn pkce_shaped(v: &str) -> bool {
    (43..=128).contains(&v.len())
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
}

/// `2026-12-06T01:00:00Z` for Unix seconds, as GitHub writes `expires_at`.
pub(super) fn rfc3339(secs: u64) -> String {
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rem = secs % 86_400;
    // Days to civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Whether a host names a private, loopback, link-local or internal place,
/// which no vendor may be installed on.
pub(super) fn private_host(host: &Host<&str>) -> bool {
    match host {
        Host::Ipv4(ip) => private_v4(*ip),
        Host::Ipv6(ip) => private_v6(*ip),
        Host::Domain(d) => {
            let d = d.trim_end_matches('.').to_ascii_lowercase();
            !d.contains('.')
                || [".localhost", ".internal", ".local", ".lan", ".home.arpa"]
                    .iter()
                    .any(|s| d.ends_with(s))
                || d.parse::<IpAddr>().is_ok()
        }
    }
}

fn private_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || a == 0
        || (a == 100 && (64..128).contains(&b))
}

fn private_v6(ip: Ipv6Addr) -> bool {
    let first = ip.segments()[0];
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (first & 0xfe00) == 0xfc00
        || (first & 0xffc0) == 0xfe80
        || ip.to_ipv4_mapped().is_some_and(private_v4)
        || ip.segments()[..6] == [0x64, 0xff9b, 0, 0, 0, 0]
}

/// `bytes` as a streamed body, arriving as `mode` says.
pub(super) fn body(bytes: Bytes, mode: StreamMode) -> Body {
    type Item = Result<Frame<Bytes>, BoxError>;
    let chunks = |bytes: &Bytes, size: usize| -> Vec<Item> {
        bytes
            .chunks(size.max(1))
            .map(|c| Ok(Frame::data(Bytes::copy_from_slice(c))))
            .collect()
    };
    match mode {
        StreamMode::Whole => Full::new(bytes)
            .map_err(|never| match never {})
            .boxed_unsync(),
        StreamMode::Chunks(size) => {
            StreamBody::new(stream::iter(chunks(&bytes, size))).boxed_unsync()
        }
        StreamMode::Stall => StreamBody::new(stream::pending::<Item>()).boxed_unsync(),
        StreamMode::BreakAfter(n) => {
            let mut items: Vec<Item> = Vec::new();
            let head = bytes.slice(..n.min(bytes.len()));
            if !head.is_empty() {
                items.push(Ok(Frame::data(head)));
            }
            items.push(Err("the vendor broke the connection mid-body".into()));
            StreamBody::new(stream::iter(items)).boxed_unsync()
        }
    }
}

#[cfg(test)]
mod test;
