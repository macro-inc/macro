use super::*;

fn headers(values: &[&str]) -> http::HeaderMap {
    let mut h = http::HeaderMap::new();
    for v in values {
        h.append(http::header::WWW_AUTHENTICATE, v.parse().unwrap());
    }
    h
}

#[test]
fn www_authenticate_with_several_challenges() {
    let cs = challenges(&headers(&[
        r#"Basic realm="x", Bearer realm="mcp", scope="a b""#,
    ]));
    assert_eq!(cs.len(), 2);
    assert_eq!(cs[0].scheme, "basic");
    assert_eq!(cs[0].param("realm"), Some("x"));
    assert_eq!(cs[1].scheme, "bearer");
    assert_eq!(cs[1].scopes(), vec![Scope("a".into()), Scope("b".into())]);
}

#[test]
fn quoted_values_unescape_and_names_lowercase() {
    let c = bearer(&headers(&[
        r#"Bearer Error="insufficient_scope", scope="files:write", error_description="needs \"write\"", resource_metadata=https://mcp.example.com/.well-known/oauth-protected-resource"#,
    ]))
    .unwrap();
    assert_eq!(c.param("error"), Some("insufficient_scope"));
    assert_eq!(c.param("error_description"), Some(r#"needs "write""#));
    assert_eq!(
        c.param("resource_metadata"),
        Some("https://mcp.example.com/.well-known/oauth-protected-resource")
    );
    assert_eq!(c.scopes(), vec![Scope("files:write".into())]);
}

#[test]
fn challenges_across_headers_and_empty_values() {
    let cs = challenges(&headers(&["Basic", r#"Bearer scope="""#]));
    assert_eq!(cs.len(), 2);
    assert_eq!(cs[1].param("scope"), Some(""));
    assert!(cs[1].scopes().is_empty());
}

#[test]
fn garbage_stops_parsing_without_inventing_challenges() {
    assert!(challenges(&headers(&[r#"realm="x""#])).is_empty());
    let cs = challenges(&headers(&[r#"Bearer realm="x" ;;; scope="y""#]));
    assert_eq!(cs.len(), 1);
    assert_eq!(cs[0].param("scope"), None);
    assert!(bearer(&http::HeaderMap::new()).is_none());
}

#[test]
fn a_parameter_opening_a_second_header_belongs_to_no_challenge() {
    let cs = challenges(&headers(&["Bearer", r#"scope="x""#]));
    assert_eq!(cs.len(), 1);
    assert_eq!(cs[0].param("scope"), None);
}
