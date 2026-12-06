use super::*;

fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (name, value) in pairs {
        map.insert(*name, HeaderValue::from_static(value));
    }
    map
}

#[test]
fn fetch_metadata_decides_when_browsers_send_it() {
    assert!(!cross_site(&headers(&[("sec-fetch-site", "same-origin")])));
    assert!(!cross_site(&headers(&[("sec-fetch-site", "none")])));
    assert!(cross_site(&headers(&[("sec-fetch-site", "cross-site")])));
    assert!(cross_site(&headers(&[("sec-fetch-site", "same-site")])));
    // Fetch metadata wins over a matching Origin.
    assert!(cross_site(&headers(&[
        ("sec-fetch-site", "cross-site"),
        ("origin", "https://connect.macro.com"),
        ("host", "connect.macro.com"),
    ])));
}

#[test]
fn origin_is_compared_with_the_host_without_fetch_metadata() {
    assert!(!cross_site(&headers(&[
        ("origin", "https://connect.macro.com"),
        ("host", "connect.macro.com"),
    ])));
    assert!(!cross_site(&headers(&[
        ("origin", "http://localhost:8080"),
        ("host", "localhost:8080"),
    ])));
    assert!(cross_site(&headers(&[
        ("origin", "https://evil.example"),
        ("host", "connect.macro.com"),
    ])));
    assert!(cross_site(&headers(&[
        ("origin", "null"),
        ("host", "connect.macro.com"),
    ])));
}

#[test]
fn no_browser_headers_is_not_a_browser() {
    assert!(!cross_site(&HeaderMap::new()));
}

#[test]
fn policies_run_no_inline_code() {
    let policy = PAGE_CSP;
    assert!(policy.contains("font-src 'self'"), "{policy}");
    assert!(!policy.contains("unsafe-"), "{policy}");
    assert!(policy.contains("default-src 'none'"), "{policy}");
    assert!(policy.contains("frame-ancestors 'none'"), "{policy}");
    assert!(policy.contains("base-uri 'none'"), "{policy}");
}
