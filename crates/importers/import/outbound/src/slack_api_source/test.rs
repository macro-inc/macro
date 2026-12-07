use super::*;
use connectors_core::models::ApiResponse;
use connectors_outbound::fake::{ApiCall, FakeConnection, FakeConnectors};
use import_core::models::SlackConversationKind;
use serde_json::json;
use std::collections::HashMap;
use std::time::Duration;

const CONVERSATIONS_LIST: &str = include_str!("fixtures/conversations_list.json");
const CONVERSATIONS_MEMBERS: &str = include_str!("fixtures/conversations_members.json");
const USERS_LIST: &str = include_str!("fixtures/users_list.json");

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|import@example.com").unwrap()
}

fn answer(status: StatusCode, body: &str) -> ApiResponse {
    ApiResponse {
        status,
        headers: HeaderMap::new(),
        body: body.to_owned(),
    }
}

/// Slack's Web API as these reads use it: each method answers its fixture.
fn web_api(call: &ApiCall) -> ApiResponse {
    let body = match Url::parse(&call.url).unwrap().path() {
        "/api/conversations.list" => CONVERSATIONS_LIST,
        "/api/conversations.members" => CONVERSATIONS_MEMBERS,
        "/api/users.list" => USERS_LIST,
        _ => r#"{"ok":false,"error":"unknown_method"}"#,
    };
    answer(StatusCode::OK, body)
}

fn slack(connection: FakeConnection) -> FakeConnectors {
    FakeConnectors::new()
        .with_service_app("slack", true)
        .with_connection(&user(), connection)
}

async fn open(
    fake: &FakeConnectors,
) -> Result<SlackApiSession<impl ApiConnectionsService>, SlackSourceError> {
    SlackApiSource::new(Arc::new(fake.build()))
        .open(&user())
        .await
}

fn query(call: &ApiCall) -> HashMap<String, String> {
    Url::parse(&call.url)
        .unwrap()
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect()
}

#[tokio::test]
async fn the_three_listings_read_slacks_web_api_by_get_with_cursors() {
    let fake = slack(FakeConnection::app("slack").answering_with(web_api));
    let session = open(&fake).await.unwrap();
    let conversation = SlackConversationId::new("C0000000001").unwrap();

    let channels = session.list_conversations(None).await.unwrap();
    let members = session
        .conversation_members(&conversation, Some("page+2/=="))
        .await
        .unwrap();
    let users = session.list_users(None).await.unwrap();

    assert_eq!(channels.conversations.len(), 2);
    let public = &channels.conversations[0];
    assert_eq!(public.kind, SlackConversationKind::PublicChannel);
    assert_eq!(public.name, "example-public");
    assert_eq!(public.purpose.as_deref(), Some("Synthetic public channel"));
    assert_eq!(public.member_count, Some(3));
    assert!(!public.archived);
    let private = &channels.conversations[1];
    assert_eq!(private.kind, SlackConversationKind::PrivateChannel);
    assert_eq!(private.purpose.as_deref(), Some("Synthetic topic"));
    assert_eq!(channels.next_cursor, None);

    assert_eq!(
        members
            .members
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>(),
        ["U0000000001", "U0000000002"]
    );
    assert_eq!(
        members.next_cursor.as_deref(),
        Some("dGVhbTpVMDAwMDAwMDAwMw==")
    );

    assert_eq!(users.users.len(), 3);
    assert_eq!(users.users[0].display_name, "Example");
    assert_eq!(users.users[0].email.as_deref(), Some("human@example.com"));
    assert!(users.users[1].is_bot);
    assert_eq!(users.users[1].email, None);
    assert!(users.users[2].deleted);
    assert_eq!(users.users[2].display_name, "Example Deleted");

    let calls = fake.api_calls();
    assert_eq!(calls.len(), 3);
    assert!(calls.iter().all(|call| call.method == Method::GET
        && call.body.is_none()
        && call.url.starts_with("https://slack.com/api/")));
    assert_eq!(
        query(&calls[0]),
        HashMap::from([
            ("types".into(), "public_channel".into()),
            ("exclude_archived".into(), "false".into()),
            ("limit".into(), "200".into()),
        ])
    );
    // The cursor goes back exactly as Slack sent it, encoded.
    assert_eq!(
        query(&calls[1]),
        HashMap::from([
            ("channel".into(), "C0000000001".into()),
            ("limit".into(), "200".into()),
            ("cursor".into(), "page+2/==".into()),
        ])
    );
    assert_eq!(
        query(&calls[2]),
        HashMap::from([("limit".into(), "200".into())])
    );
}

/// Slack is read only through the connection the connectors services count
/// for Slack, with API access; anything else is "not connected".
#[tokio::test]
async fn without_a_usable_slack_api_connection_slack_is_not_connected() {
    for fake in [
        FakeConnectors::new().with_service_app("slack", true),
        slack(FakeConnection::app("slack").disabled()),
        slack(FakeConnection::app("slack").needs_reauth()),
        // Listed for MCP only: no API to read.
        FakeConnectors::new()
            .with_service_app("slack", false)
            .with_connection(&user(), FakeConnection::app("slack")),
        // A server at Slack's address is a server added by URL.
        FakeConnectors::new()
            .with_connection(&user(), FakeConnection::server("https://mcp.slack.com/mcp")),
        // Off the connector service's rollout, nothing serves Slack.
        slack(FakeConnection::app("slack")).with_connector_service_off(&user()),
        FakeConnectors::new().with_connection(&user(), FakeConnection::app("discord")),
    ] {
        assert!(matches!(
            open(&fake).await,
            Err(SlackSourceError::NotConnected)
        ));
    }

    // `slack_v2` is the Slack app too.
    let fake = FakeConnectors::new()
        .with_service_app("slack", true)
        .with_connection(
            &user(),
            FakeConnection::app("slack_v2").answering_with(web_api),
        );
    assert!(open(&fake).await.is_ok());
}

/// Whether an error is the one a case expects.
type Expected = fn(&SlackSourceError) -> bool;

#[tokio::test]
async fn slack_refusals_become_typed_errors_and_never_empty_pages() {
    let mut limited = answer(StatusCode::TOO_MANY_REQUESTS, "");
    limited
        .headers
        .insert(http::header::RETRY_AFTER, "7".parse().unwrap());
    let cases: Vec<(ApiResponse, Expected)> = vec![
        (
            limited,
            |error| matches!(error, SlackSourceError::RateLimited { retry_after } if *retry_after == Some(Duration::from_secs(7))),
        ),
        (
            answer(StatusCode::OK, r#"{"ok":false,"error":"ratelimited"}"#),
            |error| matches!(error, SlackSourceError::RateLimited { retry_after: None }),
        ),
        (
            answer(
                StatusCode::OK,
                r#"{"ok":false,"error":"missing_scope","needed":"channels:read","provided":"users:read"}"#,
            ),
            |error| matches!(error, SlackSourceError::MissingScope(scope) if scope == "channels:read"),
        ),
        (
            answer(StatusCode::OK, r#"{"ok":false,"error":"token_revoked"}"#),
            |error| matches!(error, SlackSourceError::NotConnected),
        ),
        (
            answer(
                StatusCode::OK,
                r#"{"ok":false,"error":"channel_not_found"}"#,
            ),
            |error| matches!(error, SlackSourceError::Other(_)),
        ),
        (answer(StatusCode::BAD_GATEWAY, ""), |error| {
            matches!(error, SlackSourceError::Other(_))
        }),
        (answer(StatusCode::OK, "not JSON"), |error| {
            matches!(error, SlackSourceError::Other(_))
        }),
        // An `ok` answer without its rows, or no `ok` at all, is not a page.
        (answer(StatusCode::OK, r#"{"ok":true}"#), |error| {
            matches!(error, SlackSourceError::Other(_))
        }),
        (answer(StatusCode::OK, r#"{"channels":[]}"#), |error| {
            matches!(error, SlackSourceError::Other(_))
        }),
    ];
    for (response, expected) in cases {
        let fake = slack(FakeConnection::app("slack").answering_in_turn([response.clone()]));
        let error = open(&fake)
            .await
            .unwrap()
            .list_conversations(None)
            .await
            .unwrap_err();
        assert!(expected(&error), "{response:?} gave {error:?}");
    }
}

#[test]
fn conversations_need_a_valid_id_and_stated_visibility() {
    let page = parse::conversation_page(&json!({"ok": true, "channels": [
        {"id": "C123", "name": " general ", "is_private": false, "is_archived": true, "num_members": 42},
        {"id": "C124", "name": "private", "is_private": true},
        {"id": "G123", "name": "group", "is_group": true},
        {"id": "D123", "is_im": true, "is_private": false},
        {"id": "G124", "is_mpim": true},
        {"id": "C125", "name": "unknown visibility"},
        {"id": "invalid", "is_private": false}, {"name": "missing", "is_private": false}
    ], "response_metadata": {"next_cursor": " next "}}))
    .unwrap();
    assert_eq!(
        page.conversations
            .iter()
            .map(|channel| (channel.id.as_str(), &channel.kind))
            .collect::<Vec<_>>(),
        [
            ("C123", &SlackConversationKind::PublicChannel),
            ("C124", &SlackConversationKind::PrivateChannel),
            ("G123", &SlackConversationKind::PrivateChannel),
            ("D123", &SlackConversationKind::DirectMessage),
            ("G124", &SlackConversationKind::GroupDirectMessage),
        ]
    );
    assert_eq!(page.conversations[0].name, "general");
    assert!(page.conversations[0].archived);
    assert_eq!(page.conversations[0].member_count, Some(42));
    assert_eq!(page.conversations[3].name, "D123");
    assert_eq!(page.next_cursor.as_deref(), Some("next"));
}

#[test]
fn users_fall_back_from_display_to_real_name_handle_and_id() {
    let page = parse::user_page(&json!({"ok": true, "members": [
        {"id": "U123", "name": "handle", "real_name": "Real", "profile": {"display_name": " Display ", "email": " person@example.com "}},
        {"id": "U124", "name": "handle", "real_name": "Real", "profile": {"display_name": " "}, "deleted": true},
        {"id": "U125", "name": "handle", "profile": null, "is_bot": true},
        {"id": "W123"}, {"id": "bad"}, {"name": "missing"}
    ]}))
    .unwrap();
    assert_eq!(
        page.users
            .iter()
            .map(|user| user.display_name.as_str())
            .collect::<Vec<_>>(),
        ["Display", "Real", "handle", "W123"]
    );
    assert_eq!(page.users[0].email.as_deref(), Some("person@example.com"));
    assert!(page.users[1].deleted);
    assert!(page.users[2].is_bot);
    assert_eq!(page.next_cursor, None);
}

#[test]
fn members_keep_only_valid_user_ids() {
    let page = parse::member_page(
        &json!({"ok": true, "members": ["U123", "W123", "bad", {"id": "U124"}, null]}),
    )
    .unwrap();
    assert_eq!(
        page.members
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>(),
        ["U123", "W123"]
    );
}

/// The connectors' typed refusals keep their meaning: a missing scope is
/// Slack's missing scope, a dead or missing connection is not connected.
#[test]
fn connector_refusals_keep_their_meaning() {
    let slack = || {
        connectors_core::models::ConnectorKey::App(
            connectors_core::models::ConnectorId::parse("slack").unwrap(),
        )
    };
    assert!(matches!(
        connectors_error(ConnectorsError::MissingScope {
            key: slack(),
            needed: vec!["channels:read".to_owned(), "users:read".to_owned()],
        }),
        SlackSourceError::MissingScope(scopes) if scopes == "channels:read,users:read"
    ));
    assert!(matches!(
        connectors_error(ConnectorsError::NeedsReauth(slack())),
        SlackSourceError::NotConnected
    ));
    assert!(matches!(
        connectors_error(ConnectorsError::Unavailable(slack())),
        SlackSourceError::Other(_)
    ));
}
