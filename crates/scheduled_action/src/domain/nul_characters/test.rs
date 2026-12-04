use serde_json::json;

use super::*;
use crate::domain::models::{ActionKind, RunVisibility};

fn routine(task: Value) -> ActionConfiguration {
    ActionConfiguration {
        name: "Weekly digest".into(),
        trigger: serde_json::from_value(
            json!({"type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC"}),
        )
        .unwrap(),
        kind: ActionKind::Agent,
        task,
        enabled: true,
        run_visibility: RunVisibility::Unlisted,
        description: String::new(),
        appearance: None,
    }
}

fn program(steps: Value) -> ActionConfiguration {
    routine(json!({ "steps": steps }))
}

fn refused(input: &ActionConfiguration) -> String {
    match refuse_nul(input) {
        Err(error @ ActionPolicyError::NulCharacter(_)) => error.for_caller(),
        other => panic!("expected a NUL refusal, got {other:?}"),
    }
}

/// A code step that cleans control characters, as a run's code built it:
/// the escape became the character itself.
const SEND: &str = "const clean = (s: string) => s.replace(/[\\\u{0}-\\u001f]/g, '');";

#[test]
fn names_the_code_step_that_holds_one() {
    let input = program(json!([
        { "type": "code", "title": "Pick a message", "source": "export async function main() {}" },
        { "type": "code", "title": "Post the digest", "source": SEND },
    ]));

    assert_eq!(
        refused(&input),
        "the code of step 2 contains a NUL character (U+0000), which a routine can't store: \
         remove it, or where code needs one, write it as the six characters \\u0000 in the \
         code's text"
    );
}

#[test]
fn the_error_spans_record_names_no_place() {
    let input = program(json!([
        { "type": "code", "title": "Post the digest", "source": SEND,
          "knobs": [{ "type": "text", "name": "janeDoe", "label": "Label", "value": "a\u{0}b" }] },
    ]));
    let Err(error) = refuse_nul(&input) else {
        panic!("expected a NUL refusal");
    };

    assert_eq!(
        error.to_string(),
        "the routine contains a NUL character (U+0000), which a routine can't store"
    );
    assert!(
        error
            .for_caller()
            .starts_with("the code of step 1 contains")
    );
}

#[test]
fn accepts_the_escape_written_as_text() {
    let input = program(json!([
        { "type": "code", "title": "Post the digest", "source": "s.replace(/[\\u0000-\\u001f]/g, '')" },
    ]));

    assert!(refuse_nul(&input).is_ok());
}

#[test]
fn names_each_other_place_saving_stores() {
    let nul = "a\u{0}b";
    let cases = [
        (
            ActionConfiguration {
                name: nul.into(),
                ..program(json!([]))
            },
            "the name",
        ),
        (
            ActionConfiguration {
                description: nul.into(),
                ..program(json!([]))
            },
            "the description",
        ),
        (
            program(json!([{ "type": "agent", "model": "m", "instructions": nul }])),
            "the instructions of step 1 (Ask AI)",
        ),
        (
            program(json!([
                { "type": "agent", "model": "m", "instructions": "Read it" },
                {
                    "type": "code", "title": "Label it", "source": "x",
                    "knobs": [{ "type": "text", "name": "label", "label": "Label", "value": nul }],
                },
            ])),
            "knob `label` of step 2",
        ),
        (
            program(json!([{ "type": "code", "title": "Lab\u{0}el it", "source": "x" }])),
            "the title of step 1",
        ),
        (
            program(
                json!([{ "type": "code", "title": "Label it", "source": "x", "sentence": nul }]),
            ),
            "the sentence of step 1",
        ),
        (
            routine(json!({ "model": "m", "prompt": "", "user_prompt": nul })),
            "the task, at `user_prompt`",
        ),
        (
            routine(
                json!({ "model": "m", "prompt": "", "user_prompt": "x", "mcp_servers": [{ "slug": nul }] }),
            ),
            "the task, at `mcp_servers[0].slug`",
        ),
        (
            program(json!([{ "type": "code", "title": "x", "source": "x", "s\u{0}": 1 }])),
            "step 1, at `*`",
        ),
        // A key or knob name that isn't shaped like a field's name may be
        // its author's text, and isn't quoted.
        (
            routine(
                json!({ "model": "m", "prompt": "", "user_prompt": "x", "inputs": { "someone@example.com": nul } }),
            ),
            "the task, at `inputs.*`",
        ),
        (
            program(json!([{
                "type": "code", "title": "x", "source": "x",
                "knobs": [{ "type": "text", "name": "Their name", "label": "Label", "value": nul }],
            }])),
            "a knob of step 1, at `knobs[0].value`",
        ),
    ];
    for (input, place) in cases {
        let message = refused(&input);
        assert!(
            message.starts_with(&format!("{place} contains a NUL character")),
            "{message}"
        );
        // The message itself can be stored, as a check's problem is, and
        // names no text its author wrote.
        assert!(!message.contains('\0'));
        assert!(!message.contains("Label it"), "{message}");
        assert!(!message.contains("example.com"), "{message}");
        assert!(!message.contains("Their name"), "{message}");
    }
}

#[test]
fn names_a_trigger_that_holds_one() {
    let mut input = program(json!([]));
    input.trigger = serde_json::from_value(json!({
        "type": "events",
        "filters": [{ "events": ["email.message_received"], "condition": "about \u{0}money" }],
    }))
    .unwrap();

    assert!(
        refused(&input).starts_with("the trigger, at `filters[].condition` contains"),
        "{}",
        refused(&input)
    );
}

#[test]
fn refuses_a_key_that_holds_one() {
    assert!(matches!(
        refuse_nul_in_key("item-\u{0}1"),
        Err(ActionPolicyError::NulCharacter(place)) if place == "the key"
    ));
    assert!(refuse_nul_in_key("item-1").is_ok());
}
