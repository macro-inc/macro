//! The App Home views Connect publishes with `views.publish`: Block Kit JSON,
//! built from what the store read and nothing else.
//! <https://docs.slack.dev/reference/views/home-tab-views>

use chrono::{DateTime, Utc};
use serde_json::{Value, json};

use crate::domain::models::HomeState;
use crate::domain::slack::title as slack_tool_title;

const NO_CONTENTS: &str = "Macro Connect never stores message contents: only which tool an agent used, whether it worked, and when. This is Macro Connect's own MCP over Slack's Web API.";

/// Escapes text for Slack's mrkdwn, where `&`, `<`, and `>` are control
/// characters (`<` starts a link or mention).
pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A date Slack shows in the viewer's own time zone, with `fallback` where it
/// can't.
fn date_token(at: DateTime<Utc>, format: &str, fallback: &str) -> String {
    format!(
        "<!date^{}^{format}|{}>",
        at.timestamp(),
        escape(&at.format(fallback).to_string())
    )
}

fn section(text: String) -> Value {
    json!({"type": "section", "text": {"type": "mrkdwn", "text": text}})
}

fn header() -> Value {
    json!({"type": "header", "text": {"type": "plain_text", "text": "Macro Connect"}})
}

/// The Home of a user whose Slack is connected: who connected it, since when,
/// its status, the agents' recent tool calls, and the disconnect link.
pub fn home(state: &HomeState, disconnect_url: &str) -> Value {
    let customer = escape(&state.customer_name);
    let since = date_token(state.connected_at, "{date_long}", "%B %-d, %Y");
    let status = if state.needs_reauth {
        "Needs reconnecting"
    } else {
        "Active"
    };
    let activity = if state.calls.is_empty() {
        "No agent has used this connection yet.".to_owned()
    } else {
        state
            .calls
            .iter()
            .map(|call| {
                let title = slack_tool_title(&call.tool).unwrap_or_else(|| call.tool.clone());
                let outcome = if call.ok { "ok" } else { "failed" };
                let at = date_token(
                    call.called_at,
                    "{date_short_pretty} at {time}",
                    "%Y-%m-%d %H:%M UTC",
                );
                format!("• *{}*: {outcome}, {at}", escape(&title))
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    json!({
        "type": "home",
        "blocks": [
            header(),
            section(format!(
                "Slack is connected to *{customer}* through Macro Connect, since {since}.\nStatus: *{status}*"
            )),
            {"type": "divider"},
            section("*Recent activity by agents*".to_owned()),
            section(activity),
            {"type": "context", "elements": [{"type": "mrkdwn", "text": NO_CONTENTS}]},
            {"type": "actions", "elements": [{
                "type": "button",
                "action_id": "disconnect",
                "text": {"type": "plain_text", "text": "Disconnect"},
                "style": "danger",
                "url": disconnect_url,
            }]},
        ],
    })
}

/// The Home left behind when the user's Slack connection ends.
pub fn disconnected(customer_name: &str) -> Value {
    let customer = escape(customer_name);
    json!({
        "type": "home",
        "blocks": [
            header(),
            section(format!(
                "Disconnected from *{customer}*. Connect Slack again from {customer} to see your agents' activity here."
            )),
        ],
    })
}

#[cfg(test)]
mod test;
