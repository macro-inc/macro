//! The `slack` connector's tools over Slack's Web API, with the user's token.
//! Parameter names are Slack's own. Until the app is on the Marketplace, Slack
//! holds `conversations.history` and `.replies` to one call a minute and 15
//! messages for new installs; search carries most reads.
//!
//! Search goes through `assistant.search.context`, Slack's Real-time Search,
//! with the granular `search:read.*` scopes: the legacy `search:read` and its
//! `search.messages` are barred from the Marketplace. Grants made before the
//! switch hold `search:read` and keep `search.messages` (see [`search_path`]).
//! <https://docs.slack.dev/apis/web-api/real-time-search-api>

use serde::Deserialize;
use serde_json::{Value, json};

use super::ToolError;
use crate::outbound::{google_drive::DriveError, slack::SlackApi};

/// The most results `assistant.search.context` gives in one page.
const SEARCH_MAX: u32 = 20;

/// Each granular search scope and the `channel_types` value it opens.
const SEARCH_SCOPES: &[(&str, &str)] = &[
    ("search:read.public", "public_channel"),
    ("search:read.private", "private_channel"),
    ("search:read.mpim", "mpim"),
    ("search:read.im", "im"),
];

const READ_LIMIT_NOTE: &str = "Slack allows about one of these a minute per user for apps not yet on its Marketplace, 15 messages each: prefer search_messages to find things.";

pub fn has_tool(name: &str) -> bool {
    matches!(
        name,
        "search_messages"
            | "list_channels"
            | "get_channel_info"
            | "read_channel"
            | "read_thread"
            | "get_permalink"
            | "list_users"
            | "get_user"
            | "find_user_by_email"
            | "send_message"
            | "add_reaction"
            | "open_dm"
    )
}

/// A tool's title, as `tools/list` gives it.
pub fn title(name: &str) -> Option<String> {
    tools()
        .into_iter()
        .find(|tool| tool["name"] == name)
        .and_then(|tool| tool["title"].as_str().map(str::to_owned))
}

fn tool(name: &str, title: &str, description: &str, read_only: bool, input: Value) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": input,
        "annotations": {
            "title": title,
            "readOnlyHint": read_only,
            "destructiveHint": false,
            "idempotentHint": read_only,
            "openWorldHint": true,
        },
    })
}

fn string(description: &str) -> Value {
    json!({"type": "string", "description": description})
}

fn cursor() -> Value {
    string("next_cursor from the previous page's response_metadata.")
}

fn limit(max: u32, default: u32) -> Value {
    json!({"type": "integer", "minimum": 1, "maximum": max, "description": format!("Results per page (default {default}).")})
}

pub fn tools() -> Vec<Value> {
    vec![
        tool(
            "search_messages",
            "Search messages",
            "Search messages the user can see in channels, group DMs, and DMs, with Slack's search syntax (in:#channel, from:@user, before:2026-01-01, has:link).",
            true,
            json!({"type": "object", "required": ["query"], "properties": {
                "query": string("Slack search query."),
                "limit": limit(SEARCH_MAX, SEARCH_MAX),
                "cursor": cursor(),
                "sort": {"type": "string", "enum": ["score", "timestamp"]},
                "sort_dir": {"type": "string", "enum": ["asc", "desc"]},
            }}),
        ),
        tool(
            "list_channels",
            "List channels",
            "List the workspace's channels, or only the user's own with mine=true. types takes public_channel, private_channel, mpim, im, comma-separated.",
            true,
            json!({"type": "object", "properties": {
                "mine": {"type": "boolean", "description": "Only conversations the user is in."},
                "types": string("Comma-separated types (default public_channel,private_channel)."),
                "exclude_archived": {"type": "boolean", "description": "Default true."},
                "limit": limit(200, 100), "cursor": cursor(),
            }}),
        ),
        tool(
            "get_channel_info",
            "Get channel info",
            "Get a conversation's name, topic, purpose, and member count by ID.",
            true,
            json!({"type": "object", "required": ["channel"], "properties": {
                "channel": string("Conversation ID, for example C0123456789."),
            }}),
        ),
        tool(
            "read_channel",
            "Read channel",
            &format!(
                "Read a conversation's recent messages, newest first; oldest and latest bound them by message timestamp. {READ_LIMIT_NOTE}"
            ),
            true,
            json!({"type": "object", "required": ["channel"], "properties": {
                "channel": string("Conversation ID."),
                "oldest": string("Only messages after this ts."),
                "latest": string("Only messages before this ts."),
                "limit": limit(200, 15), "cursor": cursor(),
            }}),
        ),
        tool(
            "read_thread",
            "Read thread",
            &format!("Read a thread: its parent message and replies. {READ_LIMIT_NOTE}"),
            true,
            json!({"type": "object", "required": ["channel", "ts"], "properties": {
                "channel": string("Conversation ID."),
                "ts": string("The parent message's ts."),
                "limit": limit(200, 15), "cursor": cursor(),
            }}),
        ),
        tool(
            "get_permalink",
            "Get message link",
            "Get a link to a message.",
            true,
            json!({"type": "object", "required": ["channel", "message_ts"], "properties": {
                "channel": string("Conversation ID."),
                "message_ts": string("The message's ts."),
            }}),
        ),
        tool(
            "list_users",
            "List users",
            "List the workspace's members with their names, titles, and time zones.",
            true,
            json!({"type": "object", "properties": {"limit": limit(200, 100), "cursor": cursor()}}),
        ),
        tool(
            "get_user",
            "Get user",
            "Get a member's profile by user ID.",
            true,
            json!({"type": "object", "required": ["user"], "properties": {
                "user": string("User ID, for example U0123456789."),
            }}),
        ),
        tool(
            "find_user_by_email",
            "Find user by email",
            "Find a member by email address.",
            true,
            json!({"type": "object", "required": ["email"], "properties": {"email": string("Email address.")}}),
        ),
        tool(
            "send_message",
            "Send message",
            "Post a message as the user to a conversation, or reply in a thread with thread_ts. Text takes Slack's mrkdwn. For a DM, get its conversation ID from open_dm first.",
            false,
            json!({"type": "object", "required": ["channel", "text"], "properties": {
                "channel": string("Conversation ID."),
                "text": string("Message text."),
                "thread_ts": string("Reply in this message's thread."),
                "reply_broadcast": {"type": "boolean", "description": "Also post a thread reply to the channel."},
            }}),
        ),
        tool(
            "add_reaction",
            "Add reaction",
            "React to a message as the user.",
            false,
            json!({"type": "object", "required": ["channel", "timestamp", "name"], "properties": {
                "channel": string("Conversation ID."),
                "timestamp": string("The message's ts."),
                "name": string("Emoji name without colons, for example thumbsup."),
            }}),
        ),
        tool(
            "open_dm",
            "Open DM",
            "Open (or find) a direct message with one to eight members and return its conversation ID.",
            false,
            json!({"type": "object", "required": ["users"], "properties": {
                "users": string("Comma-separated user IDs."),
            }}),
        ),
    ]
}

#[derive(Default, Deserialize)]
struct Args {
    query: Option<String>,
    sort: Option<String>,
    sort_dir: Option<String>,
    mine: Option<bool>,
    types: Option<String>,
    exclude_archived: Option<bool>,
    limit: Option<u32>,
    cursor: Option<String>,
    channel: Option<String>,
    oldest: Option<String>,
    latest: Option<String>,
    ts: Option<String>,
    message_ts: Option<String>,
    user: Option<String>,
    email: Option<String>,
    text: Option<String>,
    thread_ts: Option<String>,
    reply_broadcast: Option<bool>,
    timestamp: Option<String>,
    name: Option<String>,
    users: Option<String>,
}

fn arguments(value: &Value) -> Result<Args, ToolError> {
    let value = if value.is_null() { &json!({}) } else { value };
    serde_json::from_value(value.clone())
        .map_err(|error| ToolError::Failed(format!("Invalid arguments: {error}")))
}

/// The form body of one call, checked before anything reaches Slack.
struct Form(Vec<(&'static str, String)>);

impl Form {
    fn new() -> Self {
        Self(Vec::new())
    }

    fn required(mut self, key: &'static str, value: Option<&String>) -> Result<Self, ToolError> {
        match value.map(|value| value.trim()) {
            Some(value) if !value.is_empty() => {
                self.0.push((key, value.to_owned()));
                Ok(self)
            }
            _ => Err(ToolError::Failed(format!("{key} is required"))),
        }
    }

    fn optional(mut self, key: &'static str, value: Option<&String>) -> Self {
        if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
            self.0.push((key, value.trim().to_owned()));
        }
        self
    }

    fn flag(mut self, key: &'static str, value: Option<bool>) -> Self {
        if let Some(value) = value {
            self.0.push((key, value.to_string()));
        }
        self
    }

    fn number(
        mut self,
        key: &'static str,
        value: Option<u32>,
        max: u32,
        default: Option<u32>,
    ) -> Result<Self, ToolError> {
        if let Some(value) = value.or(default) {
            if !(1..=max).contains(&value) {
                return Err(ToolError::Failed(format!(
                    "{key} must be between 1 and {max}"
                )));
            }
            self.0.push((key, value.to_string()));
        }
        Ok(self)
    }

    fn one_of(
        self,
        key: &'static str,
        value: Option<&String>,
        allowed: &[&str],
    ) -> Result<Self, ToolError> {
        if let Some(value) = value
            && !allowed.contains(&value.as_str())
        {
            return Err(ToolError::Failed(format!(
                "{key} must be one of {}",
                allowed.join(", ")
            )));
        }
        Ok(self.optional(key, value))
    }
}

/// How `search_messages` reaches Slack for one grant.
#[derive(Debug, PartialEq, Eq)]
enum SearchPath {
    /// `assistant.search.context` over these `channel_types`.
    RealTime(String),
    /// `search.messages`: a grant from before the switch, holding only
    /// `search:read`.
    Legacy,
    /// Both scopes: Real-time Search, and `search.messages` when Slack refuses
    /// it (it serves unlisted apps only in their own workspace).
    RealTimeThenLegacy(String),
}

/// Picks the search method from the scopes the user granted.
fn search_path(scopes: &[String]) -> SearchPath {
    let granted = |scope: &str| scopes.iter().any(|held| held == scope);
    let channel_types: Vec<&str> = SEARCH_SCOPES
        .iter()
        .filter(|(scope, _)| granted(scope))
        .map(|(_, channel_type)| *channel_type)
        .collect();
    let legacy = granted("search:read");
    match (channel_types.is_empty(), legacy) {
        (true, true) => SearchPath::Legacy,
        (false, true) => SearchPath::RealTimeThenLegacy(channel_types.join(",")),
        (false, false) => SearchPath::RealTime(channel_types.join(",")),
        // No search scope at all: ask anyway, so Slack's missing_scope says
        // what to reconnect for.
        (true, false) => SearchPath::RealTime("public_channel".to_owned()),
    }
}

/// The checked form of one search: Real-time Search over `channel_types`, or
/// with `None` the legacy `search.messages`, paged by cursor from the first
/// page so `next_cursor` comes back either way.
fn search_form(a: &Args, channel_types: Option<&str>) -> Result<Form, ToolError> {
    let limit_key = if channel_types.is_some() {
        "limit"
    } else {
        "count"
    };
    let cursor = match (&a.cursor, channel_types) {
        (None, None) => Some("*".to_owned()),
        (cursor, _) => cursor.clone(),
    };
    let mut form = Form::new()
        .required("query", a.query.as_ref())?
        .number(limit_key, a.limit, SEARCH_MAX, Some(SEARCH_MAX))
        .map_err(|_| ToolError::Failed(format!("limit must be between 1 and {SEARCH_MAX}")))?
        .optional("cursor", cursor.as_ref())
        .one_of("sort", a.sort.as_ref(), &["score", "timestamp"])?
        .one_of("sort_dir", a.sort_dir.as_ref(), &["asc", "desc"])?;
    if let Some(channel_types) = channel_types {
        form.0.push(("channel_types", channel_types.to_owned()));
        form.0.push(("content_types", "messages".to_owned()));
    }
    Ok(form)
}

async fn search(
    slack: &SlackApi,
    token: &str,
    scopes: &[String],
    a: &Args,
) -> Result<Value, ToolError> {
    const REAL_TIME: &str = "assistant.search.context";
    const LEGACY: &str = "search.messages";
    // Checked before anything reaches Slack, whichever method runs.
    let legacy = search_form(a, None)?;
    let answer = match search_path(scopes) {
        SearchPath::Legacy => slack.call(token, LEGACY, &legacy.0).await?,
        SearchPath::RealTime(types) => {
            let form = search_form(a, Some(&types))?;
            slack.call(token, REAL_TIME, &form.0).await?
        }
        SearchPath::RealTimeThenLegacy(types) => {
            let form = search_form(a, Some(&types))?;
            match slack.call(token, REAL_TIME, &form.0).await {
                Ok(answer) => answer,
                Err(DriveError::Unauthorized) => return Err(ToolError::Unauthorized),
                Err(_) => slack.call(token, LEGACY, &legacy.0).await?,
            }
        }
    };
    Ok(without_ok(answer))
}

fn without_ok(mut body: Value) -> Value {
    if let Some(object) = body.as_object_mut() {
        object.remove("ok");
    }
    body
}

/// Runs tool `name` with the user's token. `scopes` are what the user granted,
/// which pick how search reaches Slack.
pub async fn call(
    slack: &SlackApi,
    token: &str,
    scopes: &[String],
    name: &str,
    arguments_value: &Value,
) -> Result<Value, ToolError> {
    if !has_tool(name) {
        return Err(ToolError::Failed("Unknown tool".to_owned()));
    }
    let a = arguments(arguments_value)?;
    if name == "search_messages" {
        return search(slack, token, scopes, &a).await;
    }
    let (method, form) = match name {
        "list_channels" => (
            if a.mine == Some(true) {
                "users.conversations"
            } else {
                "conversations.list"
            },
            Form::new()
                .optional(
                    "types",
                    Some(
                        &a.types
                            .clone()
                            .unwrap_or_else(|| "public_channel,private_channel".to_owned()),
                    ),
                )
                .flag("exclude_archived", Some(a.exclude_archived.unwrap_or(true)))
                .number("limit", a.limit, 200, Some(100))?
                .optional("cursor", a.cursor.as_ref()),
        ),
        "get_channel_info" => (
            "conversations.info",
            Form::new()
                .required("channel", a.channel.as_ref())?
                .flag("include_num_members", Some(true)),
        ),
        "read_channel" => (
            "conversations.history",
            Form::new()
                .required("channel", a.channel.as_ref())?
                .optional("oldest", a.oldest.as_ref())
                .optional("latest", a.latest.as_ref())
                .number("limit", a.limit, 200, Some(15))?
                .optional("cursor", a.cursor.as_ref()),
        ),
        "read_thread" => (
            "conversations.replies",
            Form::new()
                .required("channel", a.channel.as_ref())?
                .required("ts", a.ts.as_ref())?
                .number("limit", a.limit, 200, Some(15))?
                .optional("cursor", a.cursor.as_ref()),
        ),
        "get_permalink" => (
            "chat.getPermalink",
            Form::new()
                .required("channel", a.channel.as_ref())?
                .required("message_ts", a.message_ts.as_ref())?,
        ),
        "list_users" => (
            "users.list",
            Form::new()
                .number("limit", a.limit, 200, Some(100))?
                .optional("cursor", a.cursor.as_ref()),
        ),
        "get_user" => ("users.info", Form::new().required("user", a.user.as_ref())?),
        "find_user_by_email" => (
            "users.lookupByEmail",
            Form::new().required("email", a.email.as_ref())?,
        ),
        "send_message" => (
            "chat.postMessage",
            Form::new()
                .required("channel", a.channel.as_ref())?
                .required("text", a.text.as_ref())?
                .optional("thread_ts", a.thread_ts.as_ref())
                .flag("reply_broadcast", a.reply_broadcast),
        ),
        "add_reaction" => (
            "reactions.add",
            Form::new()
                .required("channel", a.channel.as_ref())?
                .required("timestamp", a.timestamp.as_ref())?
                .required(
                    "name",
                    a.name
                        .as_ref()
                        .map(|name| name.trim_matches(':').to_owned())
                        .as_ref(),
                )?,
        ),
        _ => (
            "conversations.open",
            Form::new()
                .required("users", a.users.as_ref())?
                .flag("return_im", Some(true)),
        ),
    };
    Ok(without_ok(slack.call(token, method, &form.0).await?))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use serde_json::{Value, json};
    use url::Url;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{body_string_contains, header, method, path},
    };

    use super::{SearchPath, SlackApi, ToolError, call, has_tool, search_path, title, tools};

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
            failed(run(&server, "get_user", json!({"user": 7})).await)
                .starts_with("Invalid arguments")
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
                ResponseTemplate::new(200)
                    .set_body_json(json!({"ok": false, "error": "not_allowed"})),
            )
            .mount(&server)
            .await;
        Mock::given(path("/api/search.messages"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"ok": true, "messages": {"total": 1}})),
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
}
