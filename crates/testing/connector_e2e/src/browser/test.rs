use bytes::Bytes;
use http::{HeaderMap, HeaderValue, StatusCode};

use super::{form_fields, next_url, unescape};
use crate::api::Reply;

fn reply(status: StatusCode, headers: HeaderMap, body: &str) -> Reply {
    Reply {
        status,
        headers,
        body: Bytes::from(body.to_owned()),
        frames: 1,
        broke: None,
    }
}

#[test]
fn a_303_goes_to_its_location() {
    let mut headers = HeaderMap::new();
    headers.insert(
        "location",
        HeaderValue::from_static("https://vendor.example.com/authorize?a=1"),
    );
    let next = next_url(&reply(StatusCode::SEE_OTHER, headers, ""));
    assert_eq!(
        next.map(|u| u.to_string()),
        Some("https://vendor.example.com/authorize?a=1".to_owned())
    );
}

#[test]
fn a_continue_page_goes_to_its_unescaped_meta_refresh() {
    let page = r#"<meta http-equiv="refresh" content="0;url=https:&#x2f;&#x2f;v.example.com&#x2f;a?x=1&amp;y=2">"#;
    let next = next_url(&reply(StatusCode::OK, HeaderMap::new(), page));
    assert_eq!(
        next.map(|u| u.to_string()),
        Some("https://v.example.com/a?x=1&y=2".to_owned())
    );
}

#[test]
fn a_form_page_lists_its_input_names_in_order() {
    let page = r#"<form method="post">
        <input id="field-1" name="shop" type="text" autocomplete="off">
        <input id="field-2" name="api_key" type="password" autocomplete="off">
        </form>"#;
    let reply = reply(StatusCode::OK, HeaderMap::new(), page);
    assert_eq!(form_fields(&reply), ["shop", "api_key"]);
    assert_eq!(next_url(&reply), None);
}

#[test]
fn unescape_decodes_once_named_and_numeric_entities() {
    assert_eq!(unescape("&amp;lt;"), "&lt;");
    assert_eq!(unescape("a&#38;b&#x2f;c&quot;"), "a&b/c\"");
}
