use std::collections::HashSet;

use serde_json::{Value, json};
use url::Url;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_string_contains, header, method, path},
};

use super::{SearchPath, ToolError, call, has_tool, search_path, title, tools};
use crate::outbound::slack::SlackApi;

/// The user scopes the registry asks for today.
const GRANTED: &[&str] = &[
    "channels:history",
    "search:read.im",
    "search:read.mpim",
    "search:read.private",
    "search:read.public",
];

fn scopes(granted: &[&str]) -> Vec<String> {
    granted.iter().map(|scope| (*scope).to_owned()).collect()
}

async fn run(server: &MockServer, name: &str, args: Value) -> Result<Value, ToolError> {
    run_with(server, GRANTED, name, args).await
}

async fn run_with(
    server: &MockServer,
    granted: &[&str],
    name: &str,
    args: Value,
) -> Result<Value, ToolError> {
    let api = SlackApi::with_base_url(Url::parse(&server.uri()).unwrap()).unwrap();
    call(&api, "xoxp-token", &scopes(granted), name, &args).await
}

fn failed(result: Result<Value, ToolError>) -> String {
    match result {
        Err(ToolError::Failed(message)) => message,
        Err(ToolError::Unauthorized) => panic!("unauthorized"),
        Ok(value) => panic!("succeeded: {value}"),
    }
}

/// `name` with `args` posts `fields` to `/api/<method>` with the user's
/// token, and returns Slack's answer without `ok`.
async fn check(name: &str, args: Value, slack_method: &str, fields: &[&str]) {
    let server = MockServer::start().await;
    let mut mock = Mock::given(method("POST"))
        .and(path(format!("/api/{slack_method}")))
        .and(header("authorization", "Bearer xoxp-token"));
    for field in fields {
        mock = mock.and(body_string_contains(*field));
    }
    mock.respond_with(
        ResponseTemplate::new(200).set_body_json(json!({"ok": true, "items": [name]})),
    )
    .expect(1)
    .mount(&server)
    .await;
    assert_eq!(
        run(&server, name, args)
            .await
            .unwrap_or_else(|_| panic!("{name} failed")),
        json!({"items": [name]})
    );
    server.verify().await;
}

#[test]
fn tool_names_are_unique_and_only_writes_say_so() {
    let definitions = tools();
    let names: HashSet<_> = definitions
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(definitions.len(), 12);
    assert_eq!(names.len(), definitions.len());
    let writes: Vec<_> = definitions
        .iter()
        .filter(|tool| tool["annotations"]["readOnlyHint"] == false)
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(writes, ["send_message", "add_reaction", "open_dm"]);
    for tool in &definitions {
        assert!(has_tool(tool["name"].as_str().unwrap()));
        assert_eq!(tool["annotations"]["destructiveHint"], false);
    }
    assert!(!has_tool("delete_message"));
    assert_eq!(title("send_message").as_deref(), Some("Send message"));
    assert_eq!(title("delete_message"), None);
}

#[tokio::test]
async fn reads_call_slacks_methods_with_slacks_names() {
    check(
        "search_messages",
        json!({"query": "in:#general launch", "sort": "timestamp"}),
        "assistant.search.context",
        &[
            "query=in%3A%23general+launch",
            "limit=20",
            "sort=timestamp",
            "channel_types=public_channel%2Cprivate_channel%2Cmpim%2Cim",
            "content_types=messages",
        ],
    )
    .await;
    check(
        "list_channels",
        json!({}),
        "conversations.list",
        &[
            "types=public_channel%2Cprivate_channel",
            "exclude_archived=true",
            "limit=100",
        ],
    )
    .await;
    check(
        "list_channels",
        json!({"mine": true, "types": "im", "cursor": "c2"}),
        "users.conversations",
        &["types=im", "cursor=c2"],
    )
    .await;
    check(
        "get_channel_info",
        json!({"channel": "C1"}),
        "conversations.info",
        &["channel=C1"],
    )
    .await;
    check(
        "read_channel",
        json!({"channel": "C1", "oldest": "1.0"}),
        "conversations.history",
        &["channel=C1", "oldest=1.0", "limit=15"],
    )
    .await;
    check(
        "read_thread",
        json!({"channel": "C1", "ts": "2.0"}),
        "conversations.replies",
        &["channel=C1", "ts=2.0", "limit=15"],
    )
    .await;
    check(
        "get_permalink",
        json!({"channel": "C1", "message_ts": "2.0"}),
        "chat.getPermalink",
        &["message_ts=2.0"],
    )
    .await;
    check("list_users", json!({}), "users.list", &["limit=100"]).await;
    check(
        "get_user",
        json!({"user": "U1"}),
        "users.info",
        &["user=U1"],
    )
    .await;
    check(
        "find_user_by_email",
        json!({"email": "a@b.example"}),
        "users.lookupByEmail",
        &["email=a%40b.example"],
    )
    .await;
}

#[tokio::test]
async fn writes_post_as_the_user() {
    check(
        "send_message",
        json!({"channel": "C1", "text": "hi *there*", "thread_ts": "2.0"}),
        "chat.postMessage",
        &["channel=C1", "text=hi+*there*", "thread_ts=2.0"],
    )
    .await;
    check(
        "add_reaction",
        json!({"channel": "C1", "timestamp": "2.0", "name": ":eyes:"}),
        "reactions.add",
        &["name=eyes"],
    )
    .await;
    check(
        "open_dm",
        json!({"users": "U1,U2"}),
        "conversations.open",
        &["users=U1%2CU2"],
    )
    .await;
}

#[tokio::test]
async fn bad_input_never_reaches_slack() {
    let server = MockServer::start().await;
    assert_eq!(
        failed(
            run(
                &server,
                "send_message",
                json!({"channel": "C1", "text": " "})
            )
            .await
        ),
        "text is required"
    );
    assert_eq!(
        failed(
            run(
                &server,
                "search_messages",
                json!({"query": "a", "limit": 21})
            )
            .await
        ),
        "limit must be between 1 and 20"
    );
    assert_eq!(
        failed(
            run_with(
                &server,
                &["search:read"],
                "search_messages",
                json!({"query": "a", "limit": 0})
            )
            .await
        ),
        "limit must be between 1 and 20"
    );
    assert!(
        failed(
            run(
                &server,
                "search_messages",
                json!({"query": "a", "sort": "best"})
            )
            .await
        )
        .starts_with("sort must be one of")
    );
    assert!(
        failed(run(&server, "get_user", json!({"user": 7})).await).starts_with("Invalid arguments")
    );
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn slack_errors_read_plainly_and_dead_tokens_ask_for_a_refresh() {
    let server = MockServer::start().await;
    Mock::given(path("/api/users.info"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"ok": false, "error": "user_not_found"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/api/assistant.search.context"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"ok": false, "error": "missing_scope", "needed": "search:read.public"}),
        ))
        .mount(&server)
        .await;
    Mock::given(path("/api/conversations.history"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "42"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/api/users.list"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"ok": false, "error": "token_revoked"})),
        )
        .mount(&server)
        .await;
    assert_eq!(
        failed(run(&server, "get_user", json!({"user": "U9"})).await),
        "Slack Web API returned 200: user_not_found"
    );
    assert!(
        failed(run(&server, "search_messages", json!({"query": "a"})).await)
            .contains("needs scope search:read.public")
    );
    assert!(
        failed(run(&server, "read_channel", json!({"channel": "C1"})).await)
            .contains("try again in 42 seconds")
    );
    assert!(matches!(
        run(&server, "list_users", json!({})).await,
        Err(ToolError::Unauthorized)
    ));
    server.verify().await;
}

#[tokio::test]
async fn a_read_slack_fails_is_sent_again() {
    let reads = [
        (
            "search_messages",
            json!({"query": "a"}),
            "assistant.search.context",
        ),
        ("list_channels", json!({}), "conversations.list"),
        (
            "list_channels",
            json!({"mine": true}),
            "users.conversations",
        ),
        (
            "get_channel_info",
            json!({"channel": "C1"}),
            "conversations.info",
        ),
        (
            "read_channel",
            json!({"channel": "C1"}),
            "conversations.history",
        ),
        (
            "read_thread",
            json!({"channel": "C1", "ts": "2.0"}),
            "conversations.replies",
        ),
        (
            "get_permalink",
            json!({"channel": "C1", "message_ts": "2.0"}),
            "chat.getPermalink",
        ),
        ("list_users", json!({}), "users.list"),
        ("get_user", json!({"user": "U1"}), "users.info"),
        (
            "find_user_by_email",
            json!({"email": "a@b.c"}),
            "users.lookupByEmail",
        ),
    ];
    let read_only: HashSet<_> = tools()
        .into_iter()
        .filter(|tool| tool["annotations"]["readOnlyHint"] == true)
        .map(|tool| tool["name"].as_str().unwrap().to_owned())
        .collect();
    let tried: HashSet<_> = reads.iter().map(|(name, ..)| (*name).to_owned()).collect();
    assert_eq!(tried, read_only);
    for (name, args, slack_method) in reads {
        let server = MockServer::start().await;
        Mock::given(path(format!("/api/{slack_method}")))
            .respond_with(ResponseTemplate::new(503))
            .up_to_n_times(1)
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(path(format!("/api/{slack_method}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            run(&server, name, args)
                .await
                .unwrap_or_else(|_| panic!("{name} failed")),
            json!({})
        );
        server.verify().await;
    }
}

#[tokio::test]
async fn a_write_slack_fails_is_sent_once_and_says_try_again() {
    for (name, args) in [
        ("send_message", json!({"channel": "C1", "text": "hi"})),
        (
            "add_reaction",
            json!({"channel": "C1", "timestamp": "2.0", "name": "eyes"}),
        ),
        ("open_dm", json!({"users": "U1"})),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(503))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            failed(run(&server, name, args).await),
            "Slack Web API returned 503: no message; try again",
            "{name}"
        );
        server.verify().await;
    }
}

#[test]
fn search_takes_the_method_the_grant_allows() {
    let real_time = |types: &str| SearchPath::RealTime(types.to_owned());
    assert_eq!(
        search_path(&scopes(GRANTED)),
        real_time("public_channel,private_channel,mpim,im")
    );
    // Only the conversations the user granted search for.
    assert_eq!(
        search_path(&scopes(&["search:read.public", "search:read.im"])),
        real_time("public_channel,im")
    );
    // A grant from before the switch.
    assert_eq!(
        search_path(&scopes(&["channels:history", "search:read"])),
        SearchPath::Legacy
    );
    // A reconsent that kept the old scope beside the new ones.
    assert_eq!(
        search_path(&scopes(&["search:read", "search:read.public"])),
        SearchPath::RealTimeThenLegacy("public_channel".to_owned())
    );
    // No search scope: Slack's missing_scope says what to reconnect for.
    assert_eq!(
        search_path(&scopes(&["channels:history"])),
        real_time("public_channel")
    );
    // Files and people aren't messages.
    assert_eq!(
        search_path(&scopes(&["search:read.files", "search:read.users"])),
        real_time("public_channel")
    );
}

#[tokio::test]
async fn an_old_grant_searches_with_search_messages_by_cursor() {
    let server = MockServer::start().await;
    Mock::given(path("/api/search.messages"))
        .and(body_string_contains("count=5"))
        .and(body_string_contains("cursor=*"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"ok": true, "messages": {"matches": []}})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/api/search.messages"))
        .and(body_string_contains("cursor=next"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        run_with(
            &server,
            &["search:read"],
            "search_messages",
            json!({"query": "a", "limit": 5})
        )
        .await
        .unwrap(),
        json!({"messages": {"matches": []}})
    );
    assert_eq!(
        run_with(
            &server,
            &["search:read"],
            "search_messages",
            json!({"query": "a", "cursor": "next"})
        )
        .await
        .unwrap(),
        json!({})
    );
    server.verify().await;
}

#[tokio::test]
async fn real_time_search_slack_refuses_falls_back_when_the_grant_allows() {
    let both = &["search:read", "search:read.public"];
    let server = MockServer::start().await;
    Mock::given(path("/api/assistant.search.context"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"ok": false, "error": "not_allowed"})),
        )
        .mount(&server)
        .await;
    Mock::given(path("/api/search.messages"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"ok": true, "messages": {"total": 1}})),
        )
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        run_with(&server, both, "search_messages", json!({"query": "a"}))
            .await
            .unwrap(),
        json!({"messages": {"total": 1}})
    );
    // Without the old scope there's nothing to fall back to.
    assert_eq!(
        failed(run(&server, "search_messages", json!({"query": "a"})).await),
        "Slack Web API returned 200: not_allowed"
    );
    server.verify().await;
}

#[tokio::test]
async fn a_dead_token_on_real_time_search_asks_for_a_refresh_not_the_old_method() {
    let server = MockServer::start().await;
    Mock::given(path("/api/assistant.search.context"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"ok": false, "error": "token_revoked"})),
        )
        .mount(&server)
        .await;
    Mock::given(path("/api/search.messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
        .expect(0)
        .mount(&server)
        .await;
    assert!(matches!(
        run_with(
            &server,
            &["search:read", "search:read.public"],
            "search_messages",
            json!({"query": "a"})
        )
        .await,
        Err(ToolError::Unauthorized)
    ));
    server.verify().await;
}
