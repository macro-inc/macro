use connect_client::wire::SignedUp;

use super::*;
use crate::test_snapshot::assert_page;

const BASE: &str = "https://connect.example";

#[test]
fn the_signup_form() {
    assert_page("signup_form", &form(None, "", BASE));
}

#[test]
fn a_refused_signup_form_escapes_what_was_typed() {
    assert_page(
        "signup_form_refused",
        &form(
            Some("signup_limit"),
            r#""><script>x</script>@a.example"#,
            BASE,
        ),
    );
}

#[test]
fn the_created_page() {
    let signed: SignedUp = serde_json::from_value(serde_json::json!({
        "account": {"id": "01a1d07c-2f5e-7c41-9a0e-3b1f4c8d2e10", "name": "you@example.com",
            "status": "active", "redirect_origins": [], "billing_email": "you@example.com",
            "created_at": "2026-11-12T16:00:00Z", "self_serve": true},
        "key": {"id": "01a1d07c-3000-7000-8000-000000000000", "name": null, "prefix": "ck_3fQ9",
            "created_at": "2026-11-12T16:00:00Z", "last_used_at": null, "revoked_at": null,
            "current": false},
        "secret": "ck_3fQ9xW7Lr2mVtB8nKj5HdYc1ZsEa6GuP0oNiTqMvRy4"
    }))
    .unwrap();
    assert_page(
        "signup_created",
        &created(&signed, "https://a.example/?x=1&y=<2>"),
    );
}
