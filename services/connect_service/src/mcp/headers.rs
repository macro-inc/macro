//! What crosses the MCP gateway: every header, both ways, except the few
//! that must not.
//!
//! The gateway used to copy an allow list, and every header the list didn't
//! know was a vendor bug until someone added it: a missing User-Agent (Coda,
//! PR 22), MCP 2026-07-28's `Mcp-Method` and `Mcp-Param-*` (PR 211). Now a
//! header passes unless it is named here, with the reason it can't. A new
//! protocol header needs no change in Connect.
//!
//! The vendor's `Authorization` is never the client's: the gateway sets it
//! from the MCP grant ([`super::proxy`]).

use axum::http::{HeaderMap, HeaderName, header};

/// Hop-by-hop headers (RFC 9110 7.6.1): they describe one connection, not
/// the message, so neither side's reach the other.
const HOP_BY_HOP: [&str; 9] = [
    "connection",
    "keep-alive",
    "proxy-connection",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// Request headers that never reach the vendor.
const REQUEST_DENIED: [&str; 14] = [
    // The vendor's host, length, and framing are the gateway's request's.
    "host",
    "content-length",
    "expect",
    // The customer's key and session: the vendor gets the grant's token.
    "authorization",
    "cookie",
    // Who and where the caller is: the customer's site and network, which a
    // vendor has no business with. Vendors check `Origin` against their own
    // (the MCP spec tells them to), so the customer's would be refused.
    "origin",
    "referer",
    "forwarded",
    "via",
    "x-real-ip",
    // The gateway's span is the vendor's parent: it injects its own trace
    // context, and the customer's baggage isn't the vendor's.
    "traceparent",
    "tracestate",
    "baggage",
    // The gateway inspects request bodies and streams answers as they come;
    // vendors answer it uncompressed, as they always have. A compressed SSE
    // stream is buffered by most compressors, which breaks streaming.
    "accept-encoding",
];

/// Request header prefixes that never reach the vendor: Connect's own
/// (`x-connect-operator-otp`), and what the load balancer or a CDN in front of
/// the gateway adds about the caller.
const REQUEST_DENIED_PREFIXES: [&str; 4] = ["x-connect-", "x-forwarded-", "x-amzn-", "cf-"];

/// Response headers that never reach the client.
const RESPONSE_DENIED: [&str; 6] = [
    // The gateway frames its own response.
    "content-length",
    // A vendor's cookies are for the vendor's origin, not the gateway's.
    "set-cookie",
    // The vendor's challenge is about Connect's grant, not the client's key:
    // a client that followed it would try to sign in at the vendor itself.
    "www-authenticate",
    // The gateway follows no redirect, and a client can't follow one past it.
    "location",
    // Policy for the vendor's origin, wrong for the gateway's.
    "alt-svc",
    "strict-transport-security",
];

/// Response header prefixes that never reach the client: CORS answers for the
/// vendor's origin.
const RESPONSE_DENIED_PREFIXES: [&str; 1] = ["access-control-"];

/// Headers the `Connection` header names are hop-by-hop too.
fn connection_named(source: &HeaderMap) -> Vec<String> {
    source
        .get_all(header::CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(|name| name.trim().to_ascii_lowercase())
        .filter(|name| !name.is_empty())
        .collect()
}

fn copy(source: &HeaderMap, destination: &mut HeaderMap, denied: fn(&HeaderName) -> bool) {
    let named = connection_named(source);
    for (name, value) in source {
        if denied(name) || named.iter().any(|named| named == name.as_str()) {
            continue;
        }
        destination.append(name.clone(), value.clone());
    }
}

/// Whether a client's request header must not reach the vendor.
pub fn request_denied(name: &HeaderName) -> bool {
    let name = name.as_str();
    HOP_BY_HOP.contains(&name)
        || REQUEST_DENIED.contains(&name)
        || REQUEST_DENIED_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

/// Whether a vendor's response header must not reach the client.
pub fn response_denied(name: &HeaderName) -> bool {
    let name = name.as_str();
    HOP_BY_HOP.contains(&name)
        || RESPONSE_DENIED.contains(&name)
        || RESPONSE_DENIED_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

/// The client's request headers the vendor gets: all but the denied.
pub fn forward_request(source: &HeaderMap, destination: &mut HeaderMap) {
    copy(source, destination, request_denied);
}

/// The vendor's response headers the client gets: all but the denied.
pub fn forward_response(source: &HeaderMap, destination: &mut HeaderMap) {
    copy(source, destination, response_denied);
}

#[cfg(test)]
mod test {
    use axum::http::{HeaderMap, HeaderValue};

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(*name, HeaderValue::from_static(value));
        }
        map
    }

    fn names(map: &HeaderMap) -> Vec<&str> {
        let mut names: Vec<_> = map.keys().map(|name| name.as_str()).collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn a_request_keeps_everything_but_the_denied() {
        let source = headers(&[
            ("accept", "application/json, text/event-stream"),
            ("content-type", "application/json"),
            ("user-agent", "client/1.0"),
            ("mcp-session-id", "s"),
            ("mcp-protocol-version", "2026-07-28"),
            ("mcp-method", "tools/call"),
            ("mcp-param-region", "us"),
            ("last-event-id", "7"),
            ("x-some-future-header", "kept"),
            ("authorization", "Bearer customer-key"),
            ("cookie", "a=b"),
            ("host", "connect.example"),
            ("content-length", "12"),
            ("connection", "keep-alive, x-hop"),
            ("x-hop", "named by connection"),
            ("keep-alive", "timeout=5"),
            ("te", "trailers"),
            ("transfer-encoding", "chunked"),
            ("upgrade", "h2c"),
            ("expect", "100-continue"),
            ("origin", "https://customer.example"),
            ("referer", "https://customer.example/page"),
            ("forwarded", "for=1.2.3.4"),
            ("x-forwarded-for", "1.2.3.4"),
            ("x-forwarded-proto", "https"),
            ("x-real-ip", "1.2.3.4"),
            ("via", "1.1 alb"),
            ("x-amzn-trace-id", "Root=1"),
            ("cf-connecting-ip", "1.2.3.4"),
            ("x-connect-operator-otp", "123456"),
            ("traceparent", "00-0-0-01"),
            ("tracestate", "a=b"),
            ("baggage", "customer=1"),
            ("accept-encoding", "gzip"),
            ("proxy-authorization", "Basic x"),
        ]);
        let mut destination = HeaderMap::new();
        super::forward_request(&source, &mut destination);
        assert_eq!(
            names(&destination),
            [
                "accept",
                "content-type",
                "last-event-id",
                "mcp-method",
                "mcp-param-region",
                "mcp-protocol-version",
                "mcp-session-id",
                "user-agent",
                "x-some-future-header",
            ]
        );
    }

    #[test]
    fn a_response_keeps_everything_but_the_denied() {
        let source = headers(&[
            ("content-type", "text/event-stream"),
            ("content-encoding", "identity"),
            ("mcp-session-id", "vendor-session"),
            ("mcp-result-type", "complete"),
            ("retry-after", "7"),
            ("x-ratelimit-remaining", "0"),
            ("cache-control", "no-cache"),
            ("x-request-id", "r"),
            ("set-cookie", "a=b"),
            (
                "www-authenticate",
                "Bearer resource_metadata=\"https://vendor\"",
            ),
            ("location", "https://vendor.example/elsewhere"),
            ("content-length", "12"),
            ("transfer-encoding", "chunked"),
            ("connection", "close"),
            ("alt-svc", "h3=\":443\""),
            ("strict-transport-security", "max-age=1"),
            ("access-control-allow-origin", "*"),
        ]);
        let mut destination = HeaderMap::new();
        super::forward_response(&source, &mut destination);
        assert_eq!(
            names(&destination),
            [
                "cache-control",
                "content-encoding",
                "content-type",
                "mcp-result-type",
                "mcp-session-id",
                "retry-after",
                "x-ratelimit-remaining",
                "x-request-id",
            ]
        );
    }

    #[test]
    fn repeated_headers_keep_every_value() {
        let source = headers(&[("x-multi", "one"), ("x-multi", "two")]);
        let mut destination = HeaderMap::new();
        super::forward_request(&source, &mut destination);
        let values: Vec<_> = destination.get_all("x-multi").iter().collect();
        assert_eq!(values, ["one", "two"]);
    }
}
