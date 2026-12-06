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
