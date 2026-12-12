use agent_client_protocol::LineDirection::{Stderr, Stdin, Stdout};
use agent_client_protocol::schema::v1::{PromptResponse, ResourceLink, TextContent};

use super::*;

#[test]
fn a_prompt_reads_as_a_typed_request() {
    let line = Line::read(
        r#"{"jsonrpc":"2.0","id":7,"method":"session/prompt","params":{"sessionId":"s1","prompt":[{"type":"text","text":"hi"}]}}"#,
        Stdin,
    );

    let Line::ToAgent(ToAgent::Prompt {
        id,
        request: Some(request),
    }) = line
    else {
        panic!("not a prompt: {line:?}");
    };
    assert_eq!(id, RequestId::Number(7));
    assert_eq!(request.session_id, SessionId::new("s1"));
    assert_eq!(request.prompt, [ContentBlock::Text(TextContent::new("hi"))]);
}

#[test]
fn params_that_do_not_fit_read_as_absent_but_keep_the_request() {
    let line = Line::read(
        r#"{"jsonrpc":"2.0","id":"a","method":"session/prompt","params":{"sessionId":3}}"#,
        Stdin,
    );

    let Line::ToAgent(ToAgent::Prompt { id, request }) = line else {
        panic!("not a prompt: {line:?}");
    };
    assert_eq!(id, RequestId::Str("a".to_owned()));
    assert!(request.is_none());
}

#[test]
fn an_answer_keeps_its_result_raw_until_matched() {
    let Line::FromAgent(FromAgent::Answer { id, result }) = Line::read(
        r#"{"jsonrpc":"2.0","id":7,"result":{"stopReason":"end_turn"}}"#,
        Stdout,
    ) else {
        panic!("not an answer");
    };
    assert_eq!(id, RequestId::Number(7));
    let answer: PromptResponse = super::result("session/prompt", &result.unwrap()).unwrap();
    assert_eq!(
        answer.stop_reason,
        agent_client_protocol::schema::v1::StopReason::EndTurn
    );

    let Line::FromAgent(FromAgent::Answer { result, .. }) = Line::read(
        r#"{"jsonrpc":"2.0","id":8,"error":{"code":-32603,"message":"boom"}}"#,
        Stdout,
    ) else {
        panic!("not an answer");
    };
    assert_eq!(result.unwrap_err().message, "boom");
}

#[test]
fn the_client_answering_the_agent_is_an_answer_to_the_agent() {
    let line = Line::read(
        r#"{"jsonrpc":"2.0","id":0,"result":{"outcome":{"outcome":"cancelled"}}}"#,
        Stdin,
    );
    assert!(matches!(
        line,
        Line::ToAgent(ToAgent::Answer {
            id: RequestId::Number(0)
        })
    ));
}

#[test]
fn an_update_keeps_kinds_newer_than_the_schema() {
    let Line::FromAgent(FromAgent::Update { session, update }) = Line::read(
        r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"from_the_future"}}}"#,
        Stdout,
    ) else {
        panic!("not an update");
    };
    assert_eq!(session, SessionId::new("s1"));
    assert_eq!(
        update,
        serde_json::json!({"sessionUpdate": "from_the_future"})
    );
}

#[test]
fn stderr_and_text_are_not_messages() {
    assert!(matches!(
        Line::read(
            r#"{"jsonrpc":"2.0","id":1,"method":"session/prompt","params":{}}"#,
            Stderr
        ),
        Line::Other
    ));
    assert!(matches!(
        Line::read("session/prompt, but prose", Stdin),
        Line::Other
    ));
}

#[test]
fn prompt_text_shows_text_and_linked_files() {
    let prompt = [
        ContentBlock::Text(TextContent::new("build a todo app")),
        ContentBlock::ResourceLink(ResourceLink::new("spec.md", "file:///repo/spec.md")),
    ];

    assert_eq!(prompt_text(&prompt), "build a todo app\n@/repo/spec.md");
}
