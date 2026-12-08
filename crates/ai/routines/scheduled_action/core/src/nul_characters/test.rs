use serde_json::json;

use super::*;
use crate::models::{ActionKind, RunVisibility};

fn routine(task: Value) -> ActionConfiguration {
    ActionConfiguration {
        automated_runs: None,
        armed_by: None,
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
                automated_runs: None,
                armed_by: None,
                name: nul.into(),
                ..program(json!([]))
            },
            "the name",
        ),
        (
            ActionConfiguration {
                automated_runs: None,
                armed_by: None,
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

#[test]
fn names_the_place_in_a_sub_routine_definition() {
    let definition = |steps: Value, inputs: Value| {
        routine(json!({
            "steps": [{ "type": "code", "title": "Watch", "source": "export async function main() {}" }],
            "sub_routines": [
                { "id": "digest", "name": "Digest", "steps": [] },
                { "id": "check_replies", "name": "Check for replies", "inputs": inputs, "steps": steps },
            ],
        }))
    };
    let cases = [
        (
            definition(
                json!([{ "type": "agent", "instructions": "Nudge\u{0} them" }]),
                json!([]),
            ),
            "the instructions of step 1 (Ask AI) of sub-routine `check_replies`",
        ),
        (
            definition(
                json!([{ "type": "code", "title": "Look", "source": SEND,
                         "knobs": [{ "type": "text", "name": "label", "value": "a" }] }]),
                json!([]),
            ),
            "the code of step 1 of sub-routine `check_replies`",
        ),
        (
            definition(
                json!([{ "type": "code", "title": "Look", "source": "",
                         "knobs": [{ "type": "text", "name": "label", "value": "a\u{0}" }] }]),
                json!([]),
            ),
            "knob `label` of step 1 of sub-routine `check_replies`",
        ),
        (
            definition(
                json!([]),
                json!([{ "name": "threadId", "type": "text", "value": "t\u{0}" }]),
            ),
            "input `threadId` of sub-routine `check_replies`",
        ),
    ];

    for (input, place) in cases {
        assert!(
            refused(&input).starts_with(&format!("{place} contains")),
            "{place}"
        );
    }
    let mut unnamed = definition(json!([]), json!([]));
    unnamed.task["sub_routines"][1]["id"] = json!("Check replies\u{0}");
    assert!(refused(&unnamed).starts_with("sub-routine 2, at `id` contains"));
}

#[test]
fn names_the_input_a_spawn_gave_one() {
    let input = routine(json!({
        "steps": [{ "type": "code", "title": "Look", "source": "" }],
        "inputs": [{ "name": "threadId", "type": "text", "value": "t\u{0}1" }],
    }));

    assert!(refused(&input).starts_with("input `threadId` contains"));
}
