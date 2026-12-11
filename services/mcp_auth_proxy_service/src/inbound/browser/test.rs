use axum::http::{HeaderMap, HeaderValue, header};

use super::{BrowserContext, MAX_USER_AGENT_LEN};

#[test]
fn reads_the_browser_headers() {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::USER_AGENT,
        HeaderValue::from_static("Mozilla/5.0 (Linux; Android 15; wv) Chrome/140"),
    );
    headers.insert("sec-fetch-dest", HeaderValue::from_static("iframe"));
    headers.insert("sec-fetch-site", HeaderValue::from_static("cross-site"));

    assert_eq!(
        BrowserContext::from_headers(&headers, true),
        BrowserContext {
            user_agent: Some("Mozilla/5.0 (Linux; Android 15; wv) Chrome/140".to_owned()),
            fetch_dest: Some("iframe".to_owned()),
            fetch_site: Some("cross-site".to_owned()),
            has_binding_cookie: true,
        }
    );
}

#[test]
fn missing_or_blank_headers_are_absent() {
    let mut headers = HeaderMap::new();
    headers.insert(header::USER_AGENT, HeaderValue::from_static("   "));

    assert_eq!(
        BrowserContext::from_headers(&headers, false),
        BrowserContext::default()
    );
}

#[test]
fn a_long_user_agent_is_cut() {
    let mut headers = HeaderMap::new();
    let long = "a".repeat(MAX_USER_AGENT_LEN * 4);
    headers.insert(
        header::USER_AGENT,
        HeaderValue::from_str(&long).expect("header value"),
    );

    let context = BrowserContext::from_headers(&headers, false);

    assert_eq!(
        context.user_agent.map(|agent| agent.len()),
        Some(MAX_USER_AGENT_LEN)
    );
}
