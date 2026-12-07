use serde_json::json;

use super::*;

fn url(s: &str) -> Url {
    Url::parse(s).unwrap()
}

#[test]
fn a_template_matches_and_captures_whole_labels_and_segments() {
    let t = UrlPattern::parse("https://{shop}.myshopify.com/admin/{v}/token?owner=user").unwrap();
    let vars = t
        .matches(&url("https://alice-shop.myshopify.com/admin/7/token?x=1"))
        .unwrap();
    assert_eq!(vars["shop"], "alice-shop");
    assert_eq!(vars["v"], "7");
    assert_eq!(t.query, vec![("owner".into(), "user".into())]);
    for miss in [
        "https://myshopify.com/admin/7/token",
        "https://a.b.myshopify.com/admin/7/token",
        "https://alice-shop.myshopify.com/admin/7/token/x",
        "https://alice-shop.myshopify.com:8443/admin/7/token",
        "http://alice-shop.myshopify.com/admin/7/token",
    ] {
        assert!(t.matches(&url(miss)).is_none(), "{miss}");
    }
    let filled = t
        .fill(&Vars::from([
            ("shop".into(), "bob".into()),
            ("v".into(), "2".into()),
        ]))
        .unwrap();
    assert_eq!(
        filled.as_str(),
        "https://bob.myshopify.com/admin/2/token?owner=user"
    );
}

#[test]
fn bad_templates_are_refused() {
    for bad in [
        "http://x.com/a",
        "https://{shop}x.example.com/a",
        "https://x.com/v{n}",
        "https://x.com/a#f",
        "https://x.com:443/a",
    ] {
        assert!(UrlPattern::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_base_path_strips_and_keeps_the_rest() {
    let base = UrlPattern::parse_base("https://api.atlassian.com/ex/jira/{cloud_id}/")
        .unwrap()
        .path;
    let mut vars = Vars::new();
    assert_eq!(
        base.strip_prefix("/ex/jira/c-1/rest/api", &mut vars)
            .as_deref(),
        Some("/rest/api")
    );
    assert_eq!(vars["cloud_id"], "c-1");
    assert!(
        base.strip_prefix("/ex/other/c-1/x", &mut Vars::new())
            .is_none()
    );
    let empty = UrlPattern::parse_base("https://api.notion.com")
        .unwrap()
        .path;
    assert_eq!(empty.depth(), 0);
    assert_eq!(
        UrlPattern::parse_base("https://slack.com/api/")
            .unwrap()
            .path
            .depth(),
        1
    );
    assert!(UrlPattern::parse_base("https://x.com/api?v=1").is_err());
    assert_eq!(
        empty
            .strip_prefix("/v1/users/me", &mut Vars::new())
            .as_deref(),
        Some("/v1/users/me")
    );
}

#[test]
fn pointers_build_objects_and_arrays() {
    let mut v = json!({});
    set_pointer(&mut v, "/repositories/0/owner/id", json!("alice"));
    set_pointer(&mut v, "/repositories/0/owner/login", json!("Alice"));
    set_pointer(&mut v, "/bot/a~1b", json!(1));
    assert_eq!(
        v,
        json!({"repositories": [{"owner": {"id": "alice", "login": "Alice"}}], "bot": {"a/b": 1}})
    );
}
