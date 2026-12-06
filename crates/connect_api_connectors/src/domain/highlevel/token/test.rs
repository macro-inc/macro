use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};

use super::{Resolved, TokenClass, resolve_location, token_class};

/// A token shaped like HighLevel's, with `claims` as its payload.
fn jwt(claims: &Value) -> String {
    format!(
        "eyJhbGciOiJSUzI1NiJ9.{}.c2lnbmF0dXJl",
        URL_SAFE_NO_PAD.encode(claims.to_string())
    )
}

fn location() -> TokenClass {
    TokenClass::Location {
        location_id: "loc1".into(),
    }
}

fn company() -> TokenClass {
    TokenClass::Company {
        company_id: "co1".into(),
        app_id: "app1".into(),
    }
}

#[test]
fn a_tokens_class_comes_from_its_payload() {
    assert_eq!(
        token_class(&jwt(
            &json!({"authClass": "Location", "authClassId": "loc1", "oauthMeta": {"client": "app1"}})
        )),
        Ok(location())
    );
    assert_eq!(
        token_class(&jwt(
            &json!({"authClass": "Company", "authClassId": "co1", "oauthMeta": {"client": "app1"}})
        )),
        Ok(company())
    );
}

#[test]
fn a_token_connect_cant_read_is_an_error() {
    for token in [
        "not-a-jwt".to_owned(),
        "a.b".to_owned(),
        "a.b.c.d".to_owned(),
        "a.!!!.c".to_owned(),
        format!("a.{}.c", URL_SAFE_NO_PAD.encode("not json")),
        jwt(&json!({"authClass": "User", "authClassId": "u1"})),
        jwt(&json!({"authClass": "Location"})),
        jwt(&json!({"authClass": "Location", "authClassId": ""})),
        jwt(&json!({"authClass": "Company", "authClassId": "co1"})),
        jwt(&json!({"authClassId": "co1", "oauthMeta": {"client": "app1"}})),
    ] {
        assert!(token_class(&token).is_err(), "{token}");
    }
}

#[test]
fn a_location_token_serves_its_own_sub_account_only() {
    assert_eq!(
        resolve_location(&location(), None),
        Ok(Resolved::Own("loc1".into()))
    );
    assert_eq!(
        resolve_location(&location(), Some("loc1")),
        Ok(Resolved::Own("loc1".into()))
    );
    assert_eq!(
        resolve_location(&location(), Some(" ")),
        Ok(Resolved::Own("loc1".into()))
    );
    assert_eq!(
        resolve_location(&location(), Some("loc2")),
        Err("This connection is for sub-account loc1 only".into())
    );
}

#[test]
fn a_company_token_mints_for_the_sub_account_asked_for() {
    assert_eq!(
        resolve_location(&company(), Some("loc2")),
        Ok(Resolved::MintFor("loc2".into()))
    );
    assert_eq!(
        resolve_location(&company(), None),
        Err("location_id is required: this connection is an agency's; call list_locations".into())
    );
}
