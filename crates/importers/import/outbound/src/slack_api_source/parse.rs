//! Slack Web API answers as the Slack port's pages, without choosing import
//! candidates. A page Slack did not send in its documented shape is an
//! error, never an empty page.

use std::time::Duration;

use serde_json::{Map, Value};

use import_core::models::{
    SlackConversation, SlackConversationId, SlackConversationKind, SlackConversationPage,
    SlackMemberPage, SlackUser, SlackUserId, SlackUserPage,
};
use import_core::ports::SlackSourceError;

/// Slack's errors meaning the token no longer works
/// (docs.slack.dev/reference/methods, "Errors" on each method).
const TOKEN_ERRORS: &[&str] = &[
    "invalid_auth",
    "not_authed",
    "token_revoked",
    "token_expired",
    "account_inactive",
];

/// The answer when Slack says `ok`, else its refusal as an error.
/// `retry_after` is the answer's `Retry-After`, for a `ratelimited` refusal.
pub(super) fn ok(answer: Value, retry_after: Option<Duration>) -> Result<Value, SlackSourceError> {
    match answer.get("ok") {
        Some(Value::Bool(true)) => Ok(answer),
        Some(Value::Bool(false)) => Err(refusal(&answer, retry_after)),
        _ => Err(unrecognized("an answer without `ok`")),
    }
}

/// Slack's `{"ok": false, "error": …}` as the port's error. Only Slack's
/// error code is kept, never the rest of the body.
fn refusal(answer: &Value, retry_after: Option<Duration>) -> SlackSourceError {
    let code = answer
        .get("error")
        .and_then(Value::as_str)
        .unwrap_or_default();
    match code {
        "ratelimited" => SlackSourceError::RateLimited { retry_after },
        "missing_scope" => SlackSourceError::MissingScope(
            answer
                .get("needed")
                .and_then(Value::as_str)
                .filter(|needed| !needed.is_empty())
                .unwrap_or("unknown")
                .to_owned(),
        ),
        code if TOKEN_ERRORS.contains(&code) => SlackSourceError::NotConnected,
        code => SlackSourceError::Other(anyhow::anyhow!("Slack refused the read: {code}")),
    }
}

fn unrecognized(what: &str) -> SlackSourceError {
    SlackSourceError::Other(anyhow::anyhow!("Slack sent {what}"))
}

/// The rows under `key`, which must be an array.
fn rows<'a>(page: &'a Value, key: &str) -> Result<&'a Vec<Value>, SlackSourceError> {
    page.get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| unrecognized(&format!("a page without `{key}`")))
}

/// `response_metadata.next_cursor`; empty means the last page.
fn next_cursor(page: &Value) -> Option<String> {
    page.pointer("/response_metadata/next_cursor")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|cursor| !cursor.is_empty())
        .map(str::to_owned)
}

/// A `conversations.list` page.
pub(super) fn conversation_page(page: &Value) -> Result<SlackConversationPage, SlackSourceError> {
    Ok(SlackConversationPage {
        conversations: rows(page, "channels")?
            .iter()
            .filter_map(conversation)
            .collect(),
        next_cursor: next_cursor(page),
    })
}

/// A `conversations.members` page: user ids.
pub(super) fn member_page(page: &Value) -> Result<SlackMemberPage, SlackSourceError> {
    Ok(SlackMemberPage {
        members: rows(page, "members")?
            .iter()
            .filter_map(Value::as_str)
            .filter_map(SlackUserId::new)
            .collect(),
        next_cursor: next_cursor(page),
    })
}

/// A `users.list` page.
pub(super) fn user_page(page: &Value) -> Result<SlackUserPage, SlackSourceError> {
    Ok(SlackUserPage {
        users: rows(page, "members")?.iter().filter_map(user).collect(),
        next_cursor: next_cursor(page),
    })
}

fn flag(map: &Map<String, Value>, key: &str) -> Option<bool> {
    map.get(key).and_then(Value::as_bool)
}

/// One conversation object, or `None` for a row with no valid id or no
/// stated visibility: an unknown one is never taken for a public channel.
fn conversation(value: &Value) -> Option<SlackConversation> {
    let map = value.as_object()?;
    let id = map
        .get("id")
        .and_then(Value::as_str)
        .and_then(SlackConversationId::new)?;
    let kind = if flag(map, "is_im") == Some(true) {
        SlackConversationKind::DirectMessage
    } else if flag(map, "is_mpim") == Some(true) {
        SlackConversationKind::GroupDirectMessage
    } else if flag(map, "is_private") == Some(true) || flag(map, "is_group") == Some(true) {
        SlackConversationKind::PrivateChannel
    } else if flag(map, "is_private") == Some(false) {
        SlackConversationKind::PublicChannel
    } else {
        return None;
    };
    let name = map
        .get("name")
        .and_then(Value::as_str)
        .and_then(nonempty_text)
        // IMs have no name. Keep their identity and kind for the domain.
        .unwrap_or(id.as_str())
        .to_owned();
    let purpose = text_value(map, "purpose").or_else(|| text_value(map, "topic"));
    Some(SlackConversation {
        id,
        name,
        kind,
        archived: flag(map, "is_archived") == Some(true),
        member_count: map.get("num_members").and_then(Value::as_u64),
        purpose,
    })
}

/// A conversation's `{"value": …}` text field, when not blank.
fn text_value(map: &Map<String, Value>, key: &str) -> Option<String> {
    map.get(key)?
        .get("value")
        .and_then(Value::as_str)
        .and_then(nonempty_text)
        .map(str::to_owned)
}

fn nonempty_text(text: &str) -> Option<&str> {
    let text = text.trim();
    (!text.is_empty()).then_some(text)
}

/// One user object: its display name falls back to the real name, then the
/// handle, then the id. Bots and deleted users are kept, marked.
fn user(value: &Value) -> Option<SlackUser> {
    let id = value
        .get("id")
        .and_then(Value::as_str)
        .and_then(SlackUserId::new)?;
    let profile = &value["profile"];
    let display_name = [
        profile.get("display_name"),
        value.get("real_name"),
        value.get("name"),
    ]
    .into_iter()
    .flatten()
    .filter_map(Value::as_str)
    .find_map(nonempty_text)
    .unwrap_or(id.as_str())
    .to_owned();
    let email = profile
        .get("email")
        .and_then(Value::as_str)
        .and_then(nonempty_text)
        .map(str::to_owned);
    Some(SlackUser {
        id,
        display_name,
        email,
        is_bot: value.get("is_bot") == Some(&Value::Bool(true)),
        deleted: value.get("deleted") == Some(&Value::Bool(true)),
    })
}
