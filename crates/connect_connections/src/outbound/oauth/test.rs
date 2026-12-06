use connect_registry::{ApiOAuth, ApiTokenRequest, ApiTokenResponse};

use rmcp::transport::auth::AuthorizationMetadata;

use super::{
    SlackV2Body, TokenBody, TokenError, VendorFailure, refresh_lifetime, refreshed_body,
    refusal_ends_grant, registration_failure, scopes_to_request, secret_post, split_scopes,
};

/// rmcp 3.10's messages for a registration that failed: a vendor that
/// didn't answer or failed is tried again, one that refused is not.
#[test]
fn an_rmcp_registration_failure_is_read_from_its_message() {
    use rmcp::transport::auth::AuthError;
    let failed =
        |message: &str| registration_failure(&AuthError::RegistrationFailed(message.into()));
    for message in [
        "HTTP request error: error sending request for url (https://vendor.example/register)",
        "HTTP 503 Service Unavailable: <html>down</html>",
        "HTTP 502 Bad Gateway: ",
        "HTTP 429 Too Many Requests: slow down",
        "HTTP 408 Request Timeout: ",
    ] {
        assert_eq!(failed(message), VendorFailure::Transient, "{message}");
    }
    for message in [
        "HTTP 400 Bad Request: {\"error\":\"invalid_client_metadata\"}",
        "HTTP 403 Forbidden: ",
        "analyze response error: expected value at line 1 column 1",
        "Dynamic client registration not supported",
        "HTTP nonsense",
    ] {
        assert_eq!(failed(message), VendorFailure::Final, "{message}");
    }
    assert_eq!(
        registration_failure(&AuthError::NoAuthorizationSupport),
        VendorFailure::Final
    );
}

// Was a bug: HighLevel refused a dead grant's refresh with a 400 whose
// body named no RFC 6749 error, so the grant stayed active and every
// token export answered 502, which clients read as Connect being down.
#[test]
fn a_refusal_without_an_error_code_ends_the_grant_unless_connects_own_client_was_refused() {
    use connect_registry::ClientRegistration::{Cimd, CustomerApp, Dcr, OwnApp};
    use reqwest::StatusCode;
    let ends = |status: u16, body: Option<serde_json::Value>, kind| {
        let body = body.map(|body| serde_json::from_value::<TokenError>(body).unwrap());
        refusal_ends_grant(StatusCode::from_u16(status).unwrap(), body.as_ref(), kind)
    };
    let unread = || {
        Some(
            serde_json::json!({"error": "UnAuthorized!", "error_description": "Invalid refresh token"}),
        )
    };
    let nest = || Some(serde_json::json!({"statusCode": 400, "message": "Bad Request"}));
    // Refusals in a shape no RFC names: the vendor won't refresh this grant.
    for kind in [Dcr, Cimd, OwnApp, CustomerApp] {
        assert!(ends(400, unread(), kind), "{kind:?}");
        assert!(ends(400, nest(), kind), "{kind:?}");
        assert!(ends(403, Some(serde_json::json!({})), kind), "{kind:?}");
    }
    // A 401 is how a token endpoint refuses the client: Connect's own
    // client refused is Connect's to fix, and no new consent would help.
    assert!(!ends(401, unread(), OwnApp));
    assert!(!ends(401, unread(), Cimd));
    assert!(ends(401, unread(), Dcr));
    assert!(ends(401, unread(), CustomerApp));
    // The RFC's own codes keep their meaning.
    assert!(ends(
        400,
        Some(serde_json::json!({"error": "invalid_grant"})),
        OwnApp
    ));
    assert!(!ends(
        400,
        Some(serde_json::json!({"error": "invalid_scope"})),
        OwnApp
    ));
    assert!(ends(
        400,
        Some(serde_json::json!({"error": "invalid_client"})),
        Dcr
    ));
    assert!(!ends(
        400,
        Some(serde_json::json!({"error": "invalid_client"})),
        OwnApp
    ));
    assert!(!ends(
        400,
        Some(serde_json::json!({"error": "invalid_request"})),
        Dcr
    ));
    assert!(!ends(
        400,
        Some(serde_json::json!({"error": "unsupported_grant_type"})),
        Dcr
    ));
    // So does any other code: a vendor saying to try later, or one only it knows.
    for code in ["temporarily_unavailable", "slow_down", "rate_limited"] {
        assert!(
            !ends(400, Some(serde_json::json!({"error": code})), Dcr),
            "{code}"
        );
    }
    // Not JSON (a proxy's page): nothing says the vendor refused the grant.
    assert!(!ends(400, None, Dcr));
    // Only a client error refuses.
    assert!(!ends(302, unread(), Dcr));
}

#[test]
fn a_refused_refresh_logs_only_the_vendors_code() {
    let code = |body: serde_json::Value| {
        serde_json::from_value::<TokenError>(body)
            .unwrap()
            .code()
            .map(str::to_owned)
    };
    assert_eq!(
        code(
            serde_json::json!({"error": "invalid_grant", "error_description": "Refresh token expired"})
        ),
        Some("invalid_grant".to_owned())
    );
    assert_eq!(
        code(serde_json::json!({"error": "invalid_client"})),
        Some("invalid_client".to_owned())
    );
    assert_eq!(code(serde_json::json!({"message": "nope"})), None);
    assert_eq!(
        code(serde_json::json!({"error": "Bad token ya29.secret"})),
        None
    );
    assert_eq!(code(serde_json::json!({"error": "x".repeat(65)})), None);
}

fn metadata(methods: Option<&[&str]>) -> AuthorizationMetadata {
    let mut value = serde_json::json!({
        "authorization_endpoint": "https://vendor.example/authorize",
        "token_endpoint": "https://vendor.example/token",
    });
    if let Some(methods) = methods {
        value["token_endpoint_auth_methods_supported"] = serde_json::json!(methods);
    }
    serde_json::from_value(value).unwrap()
}

#[test]
fn a_secret_goes_in_basic_auth_unless_the_server_lists_methods_without_it() {
    assert!(!secret_post(&metadata(None)), "GitHub lists nothing");
    assert!(!secret_post(&metadata(Some(&[
        "client_secret_basic",
        "none"
    ]))));
    assert!(!secret_post(&metadata(Some(&[
        "client_secret_basic",
        "client_secret_post"
    ]))));
    assert!(
        secret_post(&metadata(Some(&["client_secret_post"]))),
        "Slack"
    );
    assert!(secret_post(&metadata(Some(&[
        "none",
        "client_secret_post"
    ]))));
    assert!(secret_post(&metadata(Some(&["none"]))), "Meta");
}

fn strings(scopes: &[&str]) -> Vec<String> {
    scopes.iter().map(|scope| (*scope).to_owned()).collect()
}

#[test]
fn no_scopes_asks_for_offline_access_when_the_server_lists_it() {
    let supported = strings(&["offline_access", "read", "write"]);
    assert_eq!(scopes_to_request(&[], Some(&supported)), ["offline_access"]);
}

#[test]
fn no_scopes_stays_empty_when_the_server_does_not_list_it() {
    assert!(scopes_to_request(&[], Some(&strings(&["read"]))).is_empty());
    assert!(scopes_to_request(&[], None).is_empty());
}

#[test]
fn configured_scopes_go_as_they_are() {
    let configured = strings(&["read"]);
    let supported = strings(&["offline_access", "read"]);
    assert_eq!(scopes_to_request(&configured, Some(&supported)), ["read"]);
}

#[test]
fn slacks_user_token_reads_as_a_bearer_with_each_comma_scope() {
    let body: TokenBody = serde_json::from_str(
        r#"{"ok":true,"access_token":"xoxp-1","token_type":"user","scope":"search:read,chat:write"}"#,
    )
    .unwrap();
    let api = ApiOAuth {
        authorization_url: "https://slack.com/oauth/v2_user/authorize".into(),
        token_url: "https://slack.com/api/oauth.v2.user.access".into(),
        scopes: vec![],
        scope_separator: ",".into(),
        scope_param: "scope".into(),
        authorize_params: Default::default(),
        token_request: ApiTokenRequest::FormPost,
        token_response: Default::default(),
        legacy_scopes: Default::default(),
        serves_mcp: true,
        revocation_url: None,
        revocation: connect_registry::Revocation::Token,
        revokes: None,
    };
    let grant = split_scopes(&api, body.into_grant(None, &[], None).unwrap());
    assert_eq!(grant.token_type, "Bearer");
    assert_eq!(grant.scopes, ["search:read", "chat:write"]);
}

fn slack_v2() -> ApiOAuth {
    ApiOAuth {
        authorization_url: "https://slack.com/oauth/v2/authorize".into(),
        token_url: "https://slack.com/api/oauth.v2.access".into(),
        scopes: vec!["search:read".into(), "chat:write".into()],
        scope_separator: ",".into(),
        scope_param: "user_scope".into(),
        authorize_params: Default::default(),
        token_request: ApiTokenRequest::FormPost,
        token_response: ApiTokenResponse::SlackV2,
        legacy_scopes: Default::default(),
        serves_mcp: true,
        revocation_url: None,
        revocation: connect_registry::Revocation::Token,
        revokes: None,
    }
}

fn exchange(body: serde_json::Value) -> Result<crate::domain::oauth::ApiExchange, ()> {
    let body: SlackV2Body = serde_json::from_value(body).map_err(|_| ())?;
    body.into_exchange(&slack_v2()).map_err(|_| ())
}

/// The shape Slack answered a live install with, tokens and ids replaced.
fn slack_install() -> serde_json::Value {
    serde_json::json!({
        "ok": true,
        "app_id": "A0MOCK",
        "authed_user": {
            "id": "U0MOCKUSER",
            "scope": "search:read,chat:write",
            "access_token": "xoxp-user",
            "token_type": "user"
        },
        "scope": "team:read",
        "token_type": "bot",
        "access_token": "xoxb-bot",
        "bot_user_id": "U0MOCKBOT",
        "team": {"id": "T0MOCKTEAM", "name": "Mock"},
        "enterprise": null,
        "is_enterprise_install": false
    })
}

#[test]
fn slacks_install_is_the_users_grant_and_the_workspaces_bot() {
    let exchanged = exchange(slack_install()).unwrap();
    assert_eq!(exchanged.grant.access_token, "xoxp-user");
    assert_eq!(exchanged.grant.token_type, "Bearer");
    assert_eq!(exchanged.grant.scopes, ["search:read", "chat:write"]);
    assert!(exchanged.grant.refresh_token.is_none());
    let bot = exchanged.slack_install.unwrap();
    assert_eq!(bot.team_id, "T0MOCKTEAM");
    assert_eq!(bot.slack_user_id, "U0MOCKUSER");
    assert_eq!(bot.token.as_str(), "xoxb-bot");
    assert_eq!(exchanged.workspace.as_deref(), Some("T0MOCKTEAM"));
}

#[test]
fn slacks_install_without_a_whole_bot_is_the_grant_alone() {
    for strip in ["token_type", "access_token", "team"] {
        let mut body = slack_install();
        body.as_object_mut().unwrap().remove(strip);
        let exchanged = exchange(body).unwrap();
        assert_eq!(exchanged.grant.access_token, "xoxp-user", "{strip}");
        assert!(exchanged.slack_install.is_none(), "{strip}");
    }
    let mut body = slack_install();
    body["authed_user"].as_object_mut().unwrap().remove("id");
    assert!(exchange(body).unwrap().slack_install.is_none());
    let mut body = slack_install();
    body["token_type"] = "user".into();
    assert!(exchange(body).unwrap().slack_install.is_none());
}

#[test]
fn slacks_install_fails_on_ok_false_or_without_the_users_grant() {
    assert!(exchange(serde_json::json!({"ok": false, "error": "invalid_code"})).is_err());
    let mut refused = slack_install();
    refused["ok"] = false.into();
    assert!(exchange(refused).is_err());
    let mut no_user = slack_install();
    no_user.as_object_mut().unwrap().remove("authed_user");
    assert!(exchange(no_user).is_err());
    let mut no_user_token = slack_install();
    no_user_token["authed_user"]
        .as_object_mut()
        .unwrap()
        .remove("access_token");
    assert!(exchange(no_user_token).is_err());
}

#[test]
fn a_slack_refresh_reads_the_users_grant_never_the_bots() {
    let body = serde_json::to_vec(&slack_install()).unwrap();
    let grant = refreshed_body(&slack_v2(), &body).unwrap();
    assert_eq!(grant.access_token, "xoxp-user");
    let flat = br#"{"ok":true,"access_token":"xoxp-flat","token_type":"user"}"#;
    assert_eq!(
        refreshed_body(&slack_v2(), flat).unwrap().access_token,
        "xoxp-flat"
    );
    // Standard apps read the top level, as before.
    let mut standard = slack_v2();
    standard.token_response = ApiTokenResponse::Standard;
    assert_eq!(
        refreshed_body(&standard, &body).unwrap().access_token,
        "xoxb-bot"
    );
}

#[test]
fn a_refresh_tokens_lifetime_is_read_by_either_name_and_never_breaks_a_grant() {
    let days = |body: &str| refresh_lifetime(body.as_bytes()).map(|ttl| ttl.num_days());
    assert_eq!(days(r#"{"refresh_token_expires_in": 604800}"#), Some(7));
    assert_eq!(days(r#"{"refresh_expires_in": 2592000}"#), Some(30));
    assert_eq!(
        days(r#"{"refresh_expires_in": 5, "refresh_expires_in": 0}"#),
        Some(0)
    );
    assert_eq!(days(r#"{"refresh_token_expires_in": "604800"}"#), None);
    assert_eq!(days(r#"{"expires_in": 3600}"#), None);
    // A repeated or oddly typed lifetime is no reason to refuse the grant.
    let body = br#"{"access_token":"a","refresh_token":"r","token_type":"Bearer","refresh_expires_in":5,"refresh_expires_in":"x"}"#;
    let grant = serde_json::from_slice::<TokenBody>(body)
        .unwrap()
        .into_grant(None, &[], refresh_lifetime(body))
        .unwrap();
    assert_eq!(grant.refresh_by, None);
}
