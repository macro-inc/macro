use super::{TextCallGuard, is_text_tool_call};
use rig_core::OneOrMany;
use rig_core::message::AssistantContent;

/// The reply as the reported session's model streamed it: a blank line, then
/// the call in text, cut into arbitrary deltas.
const TEXT_CALL_REPLY: &[&str] = &[
    "\n\n",
    "ca",
    "ll:default",
    "_api:ExecuteCode{acting_as:requester,",
    "source:// Read tasks\nexport async function main() {}\n}",
];

fn push_all(guard: &mut TextCallGuard, deltas: &[&str]) -> String {
    deltas.iter().map(|delta| guard.push(delta)).collect()
}

#[test]
fn a_call_written_as_text_is_held_back_whole() {
    let mut guard = TextCallGuard::default();
    assert_eq!(push_all(&mut guard, TEXT_CALL_REPLY), "\n\n");
    assert!(guard.flush().starts_with("call:default_api:ExecuteCode{"));
}

#[test]
fn a_discarded_call_leaves_nothing_for_the_next_reply() {
    let mut guard = TextCallGuard::default();
    push_all(&mut guard, TEXT_CALL_REPLY);
    guard.discard();
    assert_eq!(guard.push("Done."), "Done.");
    assert_eq!(guard.flush(), "");
}

#[test]
fn ordinary_text_passes_through_as_it_arrives() {
    let mut guard = TextCallGuard::default();
    assert_eq!(guard.push("Hello"), "Hello");
    assert_eq!(guard.push(" there.\nNext"), " there.\nNext");
    assert_eq!(guard.push(" line"), " line");
    assert_eq!(guard.flush(), "");
}

#[test]
fn a_line_that_starts_like_a_call_is_released_once_it_is_not_one() {
    let mut guard = TextCallGuard::default();
    assert_eq!(guard.push("Intro\nca"), "Intro\n");
    assert_eq!(guard.push("ll"), "");
    assert_eq!(guard.push("ing the API"), "calling the API");
    assert_eq!(guard.flush(), "");
}

#[test]
fn a_call_after_some_text_is_held_from_its_line() {
    let mut guard = TextCallGuard::default();
    assert_eq!(
        guard.push("Let me do that.\n  call:default_api:ExecuteCode{}"),
        "Let me do that.\n"
    );
    assert_eq!(guard.push(" more"), "");
    assert_eq!(guard.flush(), "  call:default_api:ExecuteCode{} more");
}

#[test]
fn a_reply_ending_mid_prefix_flushes_what_it_held() {
    let mut guard = TextCallGuard::default();
    assert_eq!(guard.push("call"), "");
    assert_eq!(guard.flush(), "call");
}

fn reply(parts: Vec<AssistantContent>) -> OneOrMany<AssistantContent> {
    OneOrMany::many(parts).expect("non-empty")
}

#[test]
fn a_text_only_reply_with_a_call_line_is_a_text_tool_call() {
    let content = reply(vec![AssistantContent::text(TEXT_CALL_REPLY.concat())]);
    assert!(is_text_tool_call(&content));
}

#[test]
fn a_reply_that_mentions_the_syntax_mid_line_is_not() {
    let content = reply(vec![AssistantContent::text(
        "Gemini writes call:default_api:X when it fails.",
    )]);
    assert!(!is_text_tool_call(&content));
}

#[test]
fn a_reply_with_a_real_tool_call_is_not() {
    let content = reply(vec![
        AssistantContent::text("call:default_api:ExecuteCode{}"),
        AssistantContent::tool_call("id", "ExecuteCode", serde_json::json!({})),
    ]);
    assert!(!is_text_tool_call(&content));
}

#[test]
fn an_abandoned_reply_returns_plain_text_and_drops_a_call() {
    let mut guard = TextCallGuard::default();
    assert_eq!(guard.push("Checking"), "Checking");
    assert_eq!(guard.abandon(), "");
    // The next reply starts a fresh line: a call on it is held.
    assert_eq!(guard.push("call:default_api:X{}"), "");
    assert_eq!(guard.abandon(), "");
    assert_eq!(guard.push("ca"), "");
    assert_eq!(guard.abandon(), "ca");
}
