use chrono::{TimeZone as _, Utc};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{disconnected, escape, home};
use crate::slack_home::store::{HomeState, ToolCall};

const LINK: &str = "https://connect.example/v1/slack/home/secret";

fn state(customer_name: &str, calls: Vec<ToolCall>) -> HomeState {
    HomeState {
        connection_id: Uuid::nil(),
        customer_name: customer_name.into(),
        connected_at: Utc.with_ymd_and_hms(2026, 11, 12, 15, 0, 0).unwrap(),
        needs_reauth: false,
        calls,
    }
}

fn call(tool: &str, ok: bool, minute: u32) -> ToolCall {
    ToolCall {
        tool: tool.into(),
        ok,
        called_at: Utc.with_ymd_and_hms(2026, 11, 13, 9, minute, 0).unwrap(),
    }
}

/// Every mrkdwn and plain text in the view, in order.
fn texts(view: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for block in view["blocks"].as_array().unwrap() {
        if let Some(text) = block["text"]["text"].as_str() {
            out.push(text.to_owned());
        }
        for element in block["elements"].as_array().into_iter().flatten() {
            if let Some(text) = element["text"].as_str() {
                out.push(text.to_owned());
            }
            if let Some(text) = element["text"]["text"].as_str() {
                out.push(text.to_owned());
            }
        }
    }
    out
}

#[test]
fn home_says_who_connected_since_when_and_what_agents_did() {
    let view = home(
        &state(
            "Macro",
            vec![
                call("send_message", true, 30),
                call("read_thread", false, 20),
            ],
        ),
        LINK,
    );
    assert_eq!(view["type"], "home");
    assert_eq!(
        view["blocks"][0],
        json!({"type": "header", "text": {"type": "plain_text", "text": "Macro Connect"}})
    );
    let texts = texts(&view);
    assert_eq!(
        texts[1],
        "Slack is connected to *Macro* through Macro Connect, since <!date^1794495600^{date_long}|November 12, 2026>.\nStatus: *Active*"
    );
    assert_eq!(texts[2], "*Recent activity by agents*");
    assert_eq!(
        texts[3],
        "• *Send message*: ok, <!date^1794562200^{date_short_pretty} at {time}|2026-11-13 09:30 UTC>\n\
         • *Read thread*: failed, <!date^1794561600^{date_short_pretty} at {time}|2026-11-13 09:20 UTC>"
    );
    assert!(texts[4].contains("never stores message contents"));
    assert!(texts[4].contains("Macro Connect's own MCP over Slack's Web API"));
    assert!(!texts.iter().any(|text| text.contains("Slack's MCP")));
    let button = &view["blocks"].as_array().unwrap().last().unwrap()["elements"][0];
    assert_eq!(button["type"], "button");
    assert_eq!(button["text"]["text"], "Disconnect");
    assert_eq!(button["style"], "danger");
    assert_eq!(button["url"], LINK);
}

#[test]
fn home_says_when_slack_needs_reconnecting() {
    let mut needs_reauth = state("Macro", vec![]);
    needs_reauth.needs_reauth = true;
    let texts = texts(&home(&needs_reauth, LINK));
    assert!(texts[1].ends_with("Status: *Needs reconnecting*"));
}

#[test]
fn home_without_calls_says_none_yet() {
    let texts = texts(&home(&state("Macro", vec![]), LINK));
    assert_eq!(texts[3], "No agent has used this connection yet.");
}

#[test]
fn unknown_tools_show_their_name() {
    let texts = texts(&home(&state("Macro", vec![call("<gone>", true, 0)]), LINK));
    assert!(texts[3].starts_with("• *&lt;gone&gt;*: ok, "));
}

#[test]
fn customer_names_are_escaped_for_mrkdwn() {
    let name = "A&B <!channel> <https://evil.example|Click>";
    let view = home(&state(name, vec![]), LINK);
    let shown = texts(&view);
    assert!(shown[1].contains("*A&amp;B &lt;!channel&gt; &lt;https://evil.example|Click&gt;*"));
    assert!(!view.to_string().contains("<!channel>"));
    let texts = texts(&disconnected(name));
    assert_eq!(
        texts[1],
        "Disconnected from *A&amp;B &lt;!channel&gt; &lt;https://evil.example|Click&gt;*. \
         Connect Slack again from A&amp;B &lt;!channel&gt; &lt;https://evil.example|Click&gt; \
         to see your agents' activity here."
    );
    assert_eq!(escape("<&>"), "&lt;&amp;&gt;");
}

/// A tool call holds the tool, whether it worked, and when: nothing an agent
/// sent or got back. Adding a field fails to compile here, so whoever adds
/// one has to look at what reaches the view.
#[test]
fn only_the_tool_outcome_and_time_reach_the_view() {
    let recorded = call("send_message", true, 0);
    let ToolCall {
        tool,
        ok,
        called_at,
    } = recorded.clone();
    let view = home(&state("Macro", vec![recorded]), LINK);
    let line = &texts(&view)[3];
    assert_eq!(
        *line,
        format!(
            "• *Send message*: {}, <!date^{}^{{date_short_pretty}} at {{time}}|{}>",
            if ok { "ok" } else { "failed" },
            called_at.timestamp(),
            called_at.format("%Y-%m-%d %H:%M UTC"),
        )
    );
    assert_eq!(tool, "send_message");
}
