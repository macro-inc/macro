use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use super::*;

fn jwt(claims: serde_json::Value) -> String {
    let enc = |v: &serde_json::Value| URL_SAFE_NO_PAD.encode(v.to_string());
    format!(
        "{}.{}.sig",
        enc(&serde_json::json!({ "alg": "RS256" })),
        enc(&claims)
    )
}

fn u(s: &str) -> Url {
    Url::parse(s).unwrap()
}

#[test]
fn an_id_token_names_its_subject_labelled_by_email_then_name() {
    let named = from_id_token(&jwt(serde_json::json!({
        "sub": "user-1", "email": "ada@example.com", "name": "Ada"
    })));
    assert_eq!(
        named,
        Some(Named {
            id: "user-1".into(),
            label: "ada@example.com".into()
        })
    );
    let named = from_id_token(&jwt(serde_json::json!({ "sub": 7, "name": "Ada" })));
    assert_eq!(
        named,
        Some(Named {
            id: "7".into(),
            label: "Ada".into()
        })
    );
    let named = from_id_token(&jwt(serde_json::json!({ "sub": "only" })));
    assert_eq!(named.map(|n| n.label), Some("only".into()));
}

#[test]
fn an_id_token_without_a_subject_or_not_a_jwt_names_no_one() {
    assert_eq!(
        from_id_token(&jwt(serde_json::json!({ "email": "a@example.com" }))),
        None
    );
    assert_eq!(from_id_token("not a jwt"), None);
    assert_eq!(from_id_token("a.%%%.c"), None);
    assert_eq!(from_id_token(&jwt(serde_json::json!({ "sub": "" }))), None);
}

#[test]
fn userinfo_takes_sub_else_id() {
    assert_eq!(
        from_userinfo(&serde_json::json!({ "id": "123", "full_name": "Ada" })),
        Some(Named {
            id: "123".into(),
            label: "Ada".into()
        })
    );
    assert_eq!(
        from_userinfo(&serde_json::json!({ "sub": "s", "id": "i" })).map(|n| n.id),
        Some("s".into())
    );
}

#[test]
fn the_token_goes_only_to_the_issuers_domain_or_the_server() {
    let server = u("https://mcp.attio.com/mcp");
    let ok = |userinfo: &str, issuer: &str| may_send_to(&u(userinfo), &u(issuer), &server);
    assert!(ok(
        "https://app.attio.com/userinfo",
        "https://app.attio.com"
    ));
    assert!(ok(
        "https://mcp.attio.com/oidc/userinfo",
        "https://app.attio.com"
    ));
    assert!(ok(
        "https://api.vercel.com/login/oauth/userinfo",
        "https://vercel.com"
    ));
    assert!(ok(
        "https://api.attio.com/userinfo",
        "https://app.attio.com"
    ));
    assert!(!ok(
        "https://evil.example.com/userinfo",
        "https://app.attio.com"
    ));
    assert!(!ok(
        "https://attio.com.evil.example/userinfo",
        "https://app.attio.com"
    ));
    // A two-label issuer's parent is a public suffix: never trusted.
    assert!(!ok("https://other.com/userinfo", "https://vercel.com"));
}
