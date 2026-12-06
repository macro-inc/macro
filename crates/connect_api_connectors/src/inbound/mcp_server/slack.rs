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
mod test;
