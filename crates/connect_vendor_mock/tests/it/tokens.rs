//! The token endpoint: code exchange, client authentication, each refresh
//! mode, each response format and error style, the clock, and revocation.

use std::time::Duration;

use connect_vendor_mock::MockVendor;
use serde_json::{Value, json};

use crate::support::{
    CLIENT_ID, CLIENT_SECRET, Fields, REDIRECT_URI, VERIFIER, authorization_url, code, connect,
    connect_registered, exchange, http, mcp, query, refresh, register, str_field, token, vendor,
    vendor_with_app,
};

const MINUTE: Duration = Duration::from_secs(60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

async fn error_of(response: reqwest::Response) -> (u16, Value) {
    let status = response.status().as_u16();
    (status, response.json().await.unwrap())
}

/// Whether the vendor's MCP endpoint takes `access_token`.
async fn works(mock: &MockVendor, access_token: &str) -> bool {
    let response = mcp(mock, Some(access_token), "ping", json!({})).await;
    // Not the status: Slack-like vendors refuse with 200 too.
    let body: Value = response.json().await.unwrap_or_default();
    body.get("result").is_some()
}

#[tokio::test]
async fn a_code_buys_tokens_shaped_by_the_profile() {
    let mock = vendor("acme_dcr").await;
    let client_id = register(&mock).await;
    let code = code(&mock, &client_id, "read write").await;

    let response = exchange(&mock, &client_id, None, &code).await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-type"], "application/json");
    assert_eq!(response.headers()["cache-control"], "no-store");
    let body: Value = response.json().await.unwrap();
    assert!(str_field(&body, "access_token").starts_with("mock-at-"));
    assert!(str_field(&body, "refresh_token").starts_with("mock-rt-"));
    assert_eq!(body["token_type"], "Bearer");
    assert_eq!(body["expires_in"], 3600);
    assert_eq!(body["scope"], "read write openid");

    let recorded = mock.recorded();
    assert_eq!(recorded.code_exchanges, 1);
    assert_eq!(
        recorded.token_requests,
        [("authorization_code".to_owned(), "none".to_owned())]
    );
}

#[tokio::test]
async fn a_code_works_once_and_a_second_use_revokes_what_the_first_bought() {
    let mock = vendor("acme_dcr").await;
    let client_id = register(&mock).await;
    let code = code(&mock, &client_id, "read").await;
    let first: Value = exchange(&mock, &client_id, None, &code)
        .await
        .json()
        .await
        .unwrap();
    assert!(works(&mock, str_field(&first, "access_token")).await);

    let (status, body) = error_of(exchange(&mock, &client_id, None, &code).await).await;
    assert_eq!(status, 400);
    assert_eq!(body["error"], "invalid_grant");
    assert!(!works(&mock, str_field(&first, "access_token")).await);
    assert_eq!(mock.recorded().code_exchanges, 1);
}

#[tokio::test]
async fn a_code_exchange_checks_pkce_the_redirect_uri_and_the_client() {
    let mock = vendor("acme_dcr").await;
    let client_id = register(&mock).await;
    let other_client = register(&mock).await;
    let code = code(&mock, &client_id, "read").await;
    let base = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
    ];
    let cases: [(&str, &Fields, &str); 6] = [
        (
            "a wrong verifier",
            &[
                ("client_id", &client_id),
                ("redirect_uri", REDIRECT_URI),
                ("code_verifier", "mock-wrong-verifier"),
            ],
            "invalid_grant",
        ),
        (
            "no verifier",
            &[("client_id", &client_id), ("redirect_uri", REDIRECT_URI)],
            "invalid_request",
        ),
        (
            "another redirect URI",
            &[
                ("client_id", &client_id),
                ("redirect_uri", "https://connect.example/other"),
                ("code_verifier", VERIFIER),
            ],
            "invalid_grant",
        ),
        (
            "no redirect URI",
            &[("client_id", &client_id), ("code_verifier", VERIFIER)],
            "invalid_grant",
        ),
        (
            "another client",
            &[
                ("client_id", &other_client),
                ("redirect_uri", REDIRECT_URI),
                ("code_verifier", VERIFIER),
            ],
            "invalid_grant",
        ),
        (
            "an unknown client",
            &[
                ("client_id", "mock-client-unknown"),
                ("redirect_uri", REDIRECT_URI),
                ("code_verifier", VERIFIER),
            ],
            "invalid_client",
        ),
    ];
    for (case, extra, error) in cases {
        let form: Vec<(&str, &str)> = base.iter().chain(extra).copied().collect();
        let (_, body) = error_of(token(&mock, &form).await).await;
        assert_eq!(body["error"], error, "{case}");
    }
    let (_, body) = error_of(
        token(
            &mock,
            &[
                ("grant_type", "authorization_code"),
                ("client_id", &client_id),
            ],
        )
        .await,
    )
    .await;
    assert_eq!(body["error"], "invalid_request", "no code");

    // None of the failures spent the code.
    let response = exchange(&mock, &client_id, None, &code).await;
    assert_eq!(response.status(), 200);
}

#[tokio::test]
async fn a_code_expires_after_ten_minutes_on_the_mock_clock() {
    let mock = vendor("acme_dcr").await;
    let client_id = register(&mock).await;

    let fresh = code(&mock, &client_id, "read").await;
    mock.advance(9 * MINUTE);
    assert_eq!(
        exchange(&mock, &client_id, None, &fresh).await.status(),
        200
    );

    let stale = code(&mock, &client_id, "read").await;
    mock.advance(10 * MINUTE);
    let (status, body) = error_of(exchange(&mock, &client_id, None, &stale).await).await;
    assert_eq!(status, 400);
    assert_eq!(body["error"], "invalid_grant");
}

#[tokio::test]
async fn unknown_and_missing_grant_types_are_refused() {
    let mock = vendor("acme_dcr").await;
    let (status, body) = error_of(token(&mock, &[("grant_type", "password")]).await).await;
    assert_eq!(status, 400);
    assert_eq!(body["error"], "unsupported_grant_type");
    let (_, body) = error_of(token(&mock, &[("client_id", "x")]).await).await;
    assert_eq!(body["error"], "invalid_request");

    let get = http().get(mock.token_url()).send().await.unwrap();
    assert_eq!(get.status(), 405);
}

#[tokio::test]
async fn a_confidential_client_authenticates_with_basic_or_post() {
    let mock = vendor_with_app("acme_static").await;

    let post = exchange(
        &mock,
        CLIENT_ID,
        Some(CLIENT_SECRET),
        &code(&mock, CLIENT_ID, "mail").await,
    )
    .await;
    assert_eq!(post.status(), 200);

    let code = code(&mock, CLIENT_ID, "mail").await;
    let basic = http()
        .post(mock.token_url())
        .basic_auth(CLIENT_ID, Some(CLIENT_SECRET))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", REDIRECT_URI),
            ("code_verifier", VERIFIER),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(basic.status(), 200);

    assert_eq!(
        mock.recorded().token_requests,
        [
            (
                "authorization_code".to_owned(),
                "client_secret_post".to_owned()
            ),
            (
                "authorization_code".to_owned(),
                "client_secret_basic".to_owned()
            ),
        ]
    );
}

#[tokio::test]
async fn bad_client_credentials_get_the_recorded_invalid_client() {
    let mock = vendor_with_app("acme_static").await;
    let code = code(&mock, CLIENT_ID, "mail").await;
    for secret in [Some("mock-wrong-secret"), None] {
        let (status, body) = error_of(exchange(&mock, CLIENT_ID, secret, &code).await).await;
        assert_eq!(status, 401, "{secret:?}");
        // Verbatim from the profile, which has it from the observation.
        assert_eq!(
            body,
            json!({"error": "invalid_client", "error_description": "The OAuth client was not found."})
        );
    }
    assert_eq!(mock.recorded().code_exchanges, 0);
}

#[tokio::test]
async fn an_auth_method_the_vendor_does_not_accept_is_invalid_client() {
    // client_secret_post only.
    let mock = vendor_with_app("acme_ok").await;
    let code = code(&mock, CLIENT_ID, "chat:write").await;
    let basic = http()
        .post(mock.token_url())
        .basic_auth(CLIENT_ID, Some(CLIENT_SECRET))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", REDIRECT_URI),
            ("code_verifier", VERIFIER),
        ])
        .send()
        .await
        .unwrap();
    let (status, body) = error_of(basic).await;
    assert_eq!(status, 200);
    assert_eq!(body, json!({"ok": false, "error": "invalid_client"}));

    // A public-client vendor is not handed a secret either.
    let public = vendor("acme_cimd").await.with_client(CLIENT_ID, None);
    let code = crate::support::code(&public, CLIENT_ID, "read").await;
    let with_secret = exchange(&public, CLIENT_ID, Some(CLIENT_SECRET), &code).await;
    assert_eq!(with_secret.status(), 401);
    assert_eq!(
        exchange(&public, CLIENT_ID, None, &code).await.status(),
        200
    );
}

#[tokio::test]
async fn a_token_request_may_be_json() {
    let mock = vendor_with_app("acme_static").await;
    let code = code(&mock, CLIENT_ID, "mail").await;
    let response = http()
        .post(mock.token_url())
        .json(&json!({
            "grant_type": "authorization_code",
            "code": code,
            "redirect_uri": REDIRECT_URI,
            "code_verifier": VERIFIER,
            "client_id": CLIENT_ID,
            "client_secret": CLIENT_SECRET,
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
}

#[tokio::test]
async fn extra_fields_ride_along_and_may_restate_a_field() {
    let google_like = vendor_with_app("acme_static").await;
    let body = connect(&google_like, "mail").await;
    assert_eq!(body["id_token"], "mock-id-token");
    assert_eq!(body["refresh_token_expires_in"], 604799);
    assert_eq!(body["expires_in"], 3599);

    let slack_like = vendor_with_app("acme_ok").await;
    let body = connect(&slack_like, "chat:write,users:read").await;
    assert_eq!(body["ok"], true);
    assert_eq!(body["authed_user"], json!({"id": "U0MOCK"}));
    assert_eq!(body["scope"], "chat:write,users:read");
}

#[tokio::test]
async fn a_grant_under_an_object_leaves_the_top_level_to_extra_fields() {
    // Slack's combined install: the user's scopes come as user_scope, the
    // user's grant goes under authed_user, and the top level is the bot's.
    let mut profile = crate::support::profile("acme_ok");
    profile.token.grant_under = Some("authed_user".to_owned());
    profile.scopes.requested_in = "user_scope".to_owned();
    for (name, value) in [
        ("token_type", toml::Value::from("bot")),
        ("access_token", toml::Value::from("xoxb-mock-bot")),
        ("scope", toml::Value::from("team:read")),
    ] {
        profile.token.extra_fields.insert(name.to_owned(), value);
    }
    let mock = MockVendor::start(profile)
        .await
        .with_client(CLIENT_ID, Some(CLIENT_SECRET));
    let url = crate::support::authorization_url_with(
        &mock,
        &[
            ("response_type", "code"),
            ("client_id", CLIENT_ID),
            ("redirect_uri", REDIRECT_URI),
            ("user_scope", "chat:write,users:read"),
            ("scope", "team:read"),
            ("state", "mock-state"),
            ("code_challenge", &crate::support::challenge()),
            ("code_challenge_method", "S256"),
        ],
    );
    let redirect = mock.consent(&url, None).await;
    let code = query(&redirect, "code").unwrap();
    let response = exchange(&mock, CLIENT_ID, Some(CLIENT_SECRET), &code).await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["ok"], true);
    assert_eq!(body["token_type"], "bot");
    assert_eq!(body["access_token"], "xoxb-mock-bot");
    assert_eq!(body["scope"], "team:read");
    let user = &body["authed_user"];
    assert_eq!(user["id"], "U0MOCK");
    assert_eq!(user["scope"], "chat:write,users:read");
    assert!(str_field(user, "access_token").starts_with("mock-at-"));
    assert!(str_field(user, "refresh_token").starts_with("mock-rt-"));
    assert!(works(&mock, str_field(user, "access_token")).await);
    assert!(!works(&mock, "xoxb-mock-bot").await);
}

#[tokio::test]
async fn scope_and_expires_in_are_left_out_where_the_vendor_leaves_them_out() {
    let cimd = vendor("acme_cimd").await.with_client(CLIENT_ID, None);
    let code = code(&cimd, CLIENT_ID, "read").await;
    let body: Value = exchange(&cimd, CLIENT_ID, None, &code)
        .await
        .json()
        .await
        .unwrap();
    assert!(body.get("scope").is_none());
    assert_eq!(body["expires_in"], 600);

    let form = vendor_with_app("acme_form").await;
    let body = connect(&form, "repo gist").await;
    assert!(body.get("expires_in").is_none());
    assert!(body.get("refresh_token").is_none());
    assert_eq!(body["scope"], "repo,gist");
}

#[tokio::test]
async fn a_form_vendor_answers_form_encoded_unless_asked_for_json() {
    let mock = vendor_with_app("acme_form").await;
    let code = code(&mock, CLIENT_ID, "repo gist").await;
    let response = http()
        .post(mock.token_url())
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", REDIRECT_URI),
            ("code_verifier", VERIFIER),
            ("client_id", CLIENT_ID),
            ("client_secret", CLIENT_SECRET),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(
        response.headers()["content-type"],
        "application/x-www-form-urlencoded; charset=utf-8"
    );
    let text = response.text().await.unwrap();
    let fields: Vec<(String, String)> = url::form_urlencoded::parse(text.as_bytes())
        .into_owned()
        .collect();
    let field = |name: &str| {
        fields
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    assert!(field("access_token").unwrap().starts_with("mock-at-"));
    assert_eq!(field("scope"), Some("repo,gist"));
    assert!(text.contains("scope=repo%2Cgist"), "{text}");
    assert_eq!(field("token_type"), Some("Bearer"));

    // Errors come in the same encoding, with 200.
    let failed = http()
        .post(mock.token_url())
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", "mock-code-unknown"),
            ("client_id", CLIENT_ID),
            ("client_secret", CLIENT_SECRET),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(failed.status(), 200);
    let text = failed.text().await.unwrap();
    assert!(
        text.starts_with("error=invalid_grant&error_description="),
        "{text}"
    );

    let (status, body) = error_of(
        token(
            &mock,
            &[
                ("grant_type", "authorization_code"),
                ("code", "mock-code-unknown"),
                ("client_id", CLIENT_ID),
                ("client_secret", CLIENT_SECRET),
            ],
        )
        .await,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(body["error"], "invalid_grant");
}

#[tokio::test]
async fn each_error_style_shapes_an_error_the_profile_does_not_record() {
    // RFC 6749: 4xx, and 401 for a client that fails authentication.
    let rfc = vendor("acme_dcr").await;
    let (status, body) =
        error_of(refresh(&rfc, "mock-client-unknown", None, "mock-rt-x").await).await;
    assert_eq!(status, 401);
    assert_eq!(body["error"], "invalid_client");
    assert!(body["error_description"].is_string());

    // Slack: 200 and {"ok": false}.
    let ok_false = vendor("acme_ok").await;
    let (status, body) =
        error_of(refresh(&ok_false, CLIENT_ID, Some(CLIENT_SECRET), "mock-rt-x").await).await;
    assert_eq!(status, 200);
    assert_eq!(body, json!({"ok": false, "error": "invalid_client"}));

    // GitHub: 200 with an error field.
    let with_200 = vendor("acme_form").await;
    let (status, body) =
        error_of(refresh(&with_200, CLIENT_ID, Some(CLIENT_SECRET), "mock-rt-x").await).await;
    assert_eq!(status, 200);
    assert_eq!(body["error"], "invalid_client");
    assert!(body.get("ok").is_none());
}

#[tokio::test]
async fn a_recorded_error_is_returned_verbatim() {
    let rfc = vendor("acme_dcr").await;
    let client_id = register(&rfc).await;
    let (status, body) = error_of(refresh(&rfc, &client_id, None, "mock-rt-unknown").await).await;
    assert_eq!(status, 400);
    assert_eq!(
        body,
        json!({"error": "invalid_grant", "error_description": "Acme says the grant is invalid"})
    );

    // The vendor's own code for the same failure.
    let ok_false = vendor_with_app("acme_ok").await;
    let (status, body) =
        error_of(refresh(&ok_false, CLIENT_ID, Some(CLIENT_SECRET), "mock-rt-unknown").await).await;
    assert_eq!(status, 200);
    assert_eq!(body, json!({"ok": false, "error": "invalid_refresh_token"}));
}

#[tokio::test]
async fn a_vendor_without_refresh_issues_no_refresh_token() {
    let mock = vendor_with_app("acme_form").await;
    let body = connect(&mock, "repo").await;
    assert!(body.get("refresh_token").is_none());
    // No expiry either: the token outlives any wait.
    mock.advance(365 * DAY);
    assert!(works(&mock, str_field(&body, "access_token")).await);
    assert_eq!(mock.recorded().refreshes, 0);
}

#[tokio::test]
async fn a_static_refresh_token_keeps_working_and_is_not_reissued() {
    let mock = vendor_with_app("acme_static").await;
    let first = connect(&mock, "mail").await;
    let refresh_token = str_field(&first, "refresh_token");

    for _ in 0..3 {
        let response = refresh(&mock, CLIENT_ID, Some(CLIENT_SECRET), refresh_token).await;
        assert_eq!(response.status(), 200);
        let body: Value = response.json().await.unwrap();
        assert!(body.get("refresh_token").is_none(), "{body}");
        assert_ne!(body["access_token"], first["access_token"]);
        assert_eq!(body["scope"], "mail openid");
        assert!(works(&mock, str_field(&body, "access_token")).await);
    }
    assert_eq!(mock.recorded().refreshes, 3);
}

#[tokio::test]
async fn a_refresh_token_dies_at_its_lifetime() {
    let mock = vendor_with_app("acme_static").await;
    let first = connect(&mock, "mail").await;
    let refresh_token = str_field(&first, "refresh_token");

    mock.advance(7 * DAY - MINUTE);
    let alive = refresh(&mock, CLIENT_ID, Some(CLIENT_SECRET), refresh_token).await;
    assert_eq!(alive.status(), 200);

    // Seven days from the grant, however often it was used.
    mock.advance(MINUTE);
    let (status, body) =
        error_of(refresh(&mock, CLIENT_ID, Some(CLIENT_SECRET), refresh_token).await).await;
    assert_eq!(status, 400);
    assert_eq!(body["error"], "invalid_grant");
}

#[tokio::test]
async fn a_rotating_refresh_returns_a_new_refresh_token() {
    let mock = vendor("acme_dcr").await;
    let (client_id, first) = connect_registered(&mock, "read").await;
    let first_refresh = str_field(&first, "refresh_token");

    let second: Value = refresh(&mock, &client_id, None, first_refresh)
        .await
        .json()
        .await
        .unwrap();
    let second_refresh = str_field(&second, "refresh_token");
    assert_ne!(second_refresh, first_refresh);
    assert_ne!(second["access_token"], first["access_token"]);
    assert_eq!(second["expires_in"], 3600);

    let third = refresh(&mock, &client_id, None, second_refresh).await;
    assert_eq!(third.status(), 200);
    assert_eq!(mock.recorded().refreshes, 2);
}

#[tokio::test]
async fn the_previous_refresh_token_still_works_inside_the_grace_window() {
    let mock = vendor("acme_dcr").await;
    let (client_id, first) = connect_registered(&mock, "read").await;
    let first_refresh = str_field(&first, "refresh_token");
    let second: Value = refresh(&mock, &client_id, None, first_refresh)
        .await
        .json()
        .await
        .unwrap();

    // A retry, as after a lost response: the same replacement comes back.
    mock.advance(Duration::from_secs(59));
    let retried = refresh(&mock, &client_id, None, first_refresh).await;
    assert_eq!(retried.status(), 200);
    let retried: Value = retried.json().await.unwrap();
    assert_eq!(retried["refresh_token"], second["refresh_token"]);

    // And the grant is intact.
    let next = refresh(&mock, &client_id, None, str_field(&second, "refresh_token")).await;
    assert_eq!(next.status(), 200);
}

#[tokio::test]
async fn reusing_a_refresh_token_after_the_grace_revokes_the_whole_grant() {
    let mock = vendor("acme_dcr").await;
    let (client_id, first) = connect_registered(&mock, "read").await;
    let first_refresh = str_field(&first, "refresh_token");
    let second: Value = refresh(&mock, &client_id, None, first_refresh)
        .await
        .json()
        .await
        .unwrap();
    assert!(works(&mock, str_field(&second, "access_token")).await);

    mock.advance(MINUTE);
    let (status, body) = error_of(refresh(&mock, &client_id, None, first_refresh).await).await;
    assert_eq!(status, 400);
    assert_eq!(body["error"], "invalid_grant");

    // The replacement and every access token went with it.
    let replacement = refresh(&mock, &client_id, None, str_field(&second, "refresh_token")).await;
    assert_eq!(replacement.status(), 400);
    assert!(!works(&mock, str_field(&first, "access_token")).await);
    assert!(!works(&mock, str_field(&second, "access_token")).await);
    assert_eq!(mock.recorded().refreshes, 1);
}

#[tokio::test]
async fn without_a_grace_window_any_reuse_revokes_the_grant() {
    let mock = vendor_with_app("acme_ok").await;
    let first = connect(&mock, "chat:write").await;
    let first_refresh = str_field(&first, "refresh_token");
    let second: Value = refresh(&mock, CLIENT_ID, Some(CLIENT_SECRET), first_refresh)
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(second["ok"], true);

    let (status, body) =
        error_of(refresh(&mock, CLIENT_ID, Some(CLIENT_SECRET), first_refresh).await).await;
    assert_eq!(status, 200);
    assert_eq!(body, json!({"ok": false, "error": "invalid_refresh_token"}));
    let (_, body) = error_of(
        refresh(
            &mock,
            CLIENT_ID,
            Some(CLIENT_SECRET),
            str_field(&second, "refresh_token"),
        )
        .await,
    )
    .await;
    assert_eq!(body["ok"], false);
}

#[tokio::test]
async fn a_rotated_refresh_token_lives_its_lifetime_from_its_own_issue() {
    let mock = vendor("acme_dcr").await;
    let (client_id, first) = connect_registered(&mock, "read").await;

    mock.advance(29 * DAY);
    let second: Value = refresh(&mock, &client_id, None, str_field(&first, "refresh_token"))
        .await
        .json()
        .await
        .unwrap();

    // Day 58: past the first token's thirty days, inside the second's.
    mock.advance(29 * DAY);
    let third = refresh(&mock, &client_id, None, str_field(&second, "refresh_token")).await;
    assert_eq!(third.status(), 200);
    let third: Value = third.json().await.unwrap();

    mock.advance(30 * DAY);
    let expired = refresh(&mock, &client_id, None, str_field(&third, "refresh_token")).await;
    assert_eq!(expired.status(), 400);
}

#[tokio::test]
async fn a_refresh_token_belongs_to_its_client() {
    let mock = vendor("acme_dcr").await;
    let (_, first) = connect_registered(&mock, "read").await;
    let thief = register(&mock).await;
    let (_, body) =
        error_of(refresh(&mock, &thief, None, str_field(&first, "refresh_token")).await).await;
    assert_eq!(body["error"], "invalid_grant");
    let (_, body) = error_of(
        token(
            &mock,
            &[("grant_type", "refresh_token"), ("client_id", &thief)],
        )
        .await,
    )
    .await;
    assert_eq!(body["error"], "invalid_request");
}

#[tokio::test]
async fn an_access_token_expires_on_the_mock_clock() {
    let mock = vendor("acme_dcr").await;
    let (client_id, first) = connect_registered(&mock, "read").await;
    let access_token = str_field(&first, "access_token");

    mock.advance(Duration::from_secs(3599));
    assert!(works(&mock, access_token).await);
    mock.advance(Duration::from_secs(1));
    assert!(!works(&mock, access_token).await);

    // Refreshing buys an hour from now.
    let second: Value = refresh(&mock, &client_id, None, str_field(&first, "refresh_token"))
        .await
        .json()
        .await
        .unwrap();
    assert!(works(&mock, str_field(&second, "access_token")).await);
}

#[tokio::test]
async fn revoking_either_token_ends_the_grant() {
    for revoked in ["refresh_token", "access_token"] {
        let mock = vendor("acme_dcr").await;
        let (client_id, first) = connect_registered(&mock, "read").await;

        let response = http()
            .post(mock.revocation_url())
            .form(&[("token", str_field(&first, revoked))])
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200, "{revoked}");

        assert!(
            !works(&mock, str_field(&first, "access_token")).await,
            "{revoked}"
        );
        let (_, body) =
            error_of(refresh(&mock, &client_id, None, str_field(&first, "refresh_token")).await)
                .await;
        assert_eq!(body["error"], "invalid_grant", "{revoked}");
        assert_eq!(mock.recorded().revocations, 1);
    }
}

#[tokio::test]
async fn revocation_follows_rfc_7009_for_unknown_and_missing_tokens() {
    let mock = vendor("acme_dcr").await;
    let unknown = http()
        .post(mock.revocation_url())
        .form(&[
            ("token", "mock-rt-unknown"),
            ("token_type_hint", "refresh_token"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(unknown.status(), 200);

    let missing = http()
        .post(mock.revocation_url())
        .form(&[("token_type_hint", "refresh_token")])
        .send()
        .await
        .unwrap();
    assert_eq!(missing.status(), 400);
    let body: Value = missing.json().await.unwrap();
    assert_eq!(body["error"], "invalid_request");
    assert_eq!(mock.recorded().revocations, 1);
}

#[tokio::test]
async fn a_vendor_that_revokes_at_its_token_endpoint_tells_the_requests_apart() {
    let mock = vendor("acme_cimd").await.with_client(CLIENT_ID, None);
    assert_eq!(mock.revocation_url(), mock.token_url());
    let code = code(&mock, CLIENT_ID, "read").await;
    let first: Value = exchange(&mock, CLIENT_ID, None, &code)
        .await
        .json()
        .await
        .unwrap();

    let response = http()
        .post(mock.revocation_url())
        .form(&[("token", str_field(&first, "refresh_token"))])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    let recorded = mock.recorded();
    assert_eq!(recorded.revocations, 1);
    assert_eq!(
        recorded.token_requests.len(),
        1,
        "the revocation is not a token request"
    );
    let refreshed = refresh(&mock, CLIENT_ID, None, str_field(&first, "refresh_token")).await;
    assert_eq!(refreshed.status(), 400);
}

#[tokio::test]
async fn a_vendor_whose_metadata_names_no_revocation_endpoint_revokes_at_revoke() {
    let mock = vendor_with_app("acme_ok").await;
    assert_eq!(mock.revocation_url(), format!("{}/revoke", mock.uri()));
    let first = connect(&mock, "chat:write").await;
    let response = http()
        .post(mock.revocation_url())
        .form(&[("token", str_field(&first, "access_token"))])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert!(!works(&mock, str_field(&first, "access_token")).await);
}

#[tokio::test]
async fn recorded_values_carry_no_secrets() {
    let mock = vendor_with_app("acme_static").await;
    let first = connect(&mock, "mail").await;
    refresh(
        &mock,
        CLIENT_ID,
        Some(CLIENT_SECRET),
        str_field(&first, "refresh_token"),
    )
    .await;
    let url = authorization_url(&mock, CLIENT_ID, "mail");
    let redirect = mock.consent(&url, None).await;

    let code = query(&redirect, "code").unwrap();

    let recorded = format!("{:?}", mock.recorded());
    for secret in [
        str_field(&first, "access_token"),
        str_field(&first, "refresh_token"),
        CLIENT_SECRET,
        VERIFIER,
        code.as_str(),
    ] {
        assert!(!recorded.contains(secret));
    }
}

#[tokio::test]
async fn a_refresh_token_needs_its_scope_when_the_profile_says_so() {
    let mut profile = crate::support::profile("acme_dcr");
    profile.token.refresh_requires_scope = Some("offline_access".to_owned());
    let mock = MockVendor::start(profile).await;
    let client_id = register(&mock).await;

    let without = exchange(
        &mock,
        &client_id,
        None,
        &code(&mock, &client_id, "read").await,
    )
    .await;
    let body: Value = without.json().await.unwrap();
    assert!(body["access_token"].is_string());
    assert!(body.get("refresh_token").is_none(), "{body}");

    let with = exchange(
        &mock,
        &client_id,
        None,
        &code(&mock, &client_id, "read offline_access").await,
    )
    .await;
    let body: Value = with.json().await.unwrap();
    assert!(str_field(&body, "refresh_token").starts_with("mock-rt-"));
}
