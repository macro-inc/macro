use chrono::{TimeZone, Utc};
use routine_program::{RoutineProgram, Step, sentence_runs};
use serde_json::{Value, json};

use super::super::{Act, MinedRule, Replay, ReplayExample, SenderKey};
use super::*;

const OWNER: &str = "macro|me@acme.test";

fn rule(act: Act, senders: &[(&str, &str)]) -> MinedRule {
    MinedRule {
        act,
        senders: senders
            .iter()
            .map(|(key, name)| {
                let key = if key.contains('@') {
                    SenderKey::Address((*key).to_owned())
                } else {
                    SenderKey::Domain((*key).to_owned())
                };
                (key, (*name).to_owned())
            })
            .collect(),
        skip_inbox: false,
        project: None,
        replay: Replay {
            fires: 14,
            agreed: 13,
            days: 30,
            examples: vec![ReplayExample {
                subject: "Invoice 12".to_owned(),
                from: "Vendor Billing".to_owned(),
                at: Utc
                    .with_ymd_and_hms(2026, 6, 1, 0, 0, 0)
                    .single()
                    .unwrap_or_default(),
                thread: None,
            }],
        },
    }
}

fn built(rule: &MinedRule) -> (MinedSuggestion, RoutineProgram) {
    let suggestion = match routine(rule, OWNER) {
        Ok(suggestion) => suggestion,
        Err(error) => panic!("{error}"),
    };
    let program = match RoutineProgram::from_task(&suggestion.routine.task) {
        Ok(program) => program,
        Err(error) => panic!("{error:?}"),
    };
    if let Err(error) = program.validate() {
        panic!("{error:?}");
    }
    (suggestion, program)
}

fn knob_values(program: &RoutineProgram) -> serde_json::Map<String, Value> {
    match program.steps.as_slice() {
        [Step::Code(step)] => {
            let Some(sentence) = step.sentence.as_deref() else {
                panic!("no sentence");
            };
            assert!(
                sentence_runs(sentence, &step.knobs).is_some(),
                "a slot of {sentence:?} names no knob"
            );
            step.knob_values()
        }
        steps => panic!("{steps:?}"),
    }
}

fn every_act() -> Vec<MinedRule> {
    let senders = [
        ("billing@vendor.test", "Vendor Billing"),
        ("shop.example", "shop.example"),
    ];
    let mut task = rule(Act::Task, &senders);
    task.project = Some("0190f4c4-0000-7000-8000-000000000001".to_owned());
    vec![
        rule(Act::Label("Receipts".to_owned()), &senders),
        rule(Act::Archive, &senders),
        rule(Act::Reply, &senders),
        rule(
            Act::Forward("books@accounting.example".to_owned()),
            &senders,
        ),
        rule(Act::Task, &senders),
        task,
    ]
}

#[test]
fn every_routine_is_a_valid_switched_off_program_on_new_mail() {
    for rule in every_act() {
        let (suggestion, program) = built(&rule);
        assert!(!suggestion.routine.enabled);
        assert_eq!(
            serde_json::to_value(&suggestion.routine.trigger).ok(),
            Some(
                json!({ "type": "events", "filters": [{ "events": ["email.message_received"] }] })
            ),
        );
        let values = knob_values(&program);
        assert_eq!(
            values.get("senders"),
            Some(&json!("billing@vendor.test, shop.example")),
            "{:?}",
            rule.act
        );
    }
}

#[test]
fn titles_and_reasons_name_the_senders_without_their_addresses() {
    for rule in every_act() {
        let (suggestion, _) = built(&rule);
        for text in [
            &suggestion.title,
            &suggestion.reason,
            &suggestion.routine.description,
        ] {
            assert!(!text.contains('@'), "{text}");
        }
        assert!(
            suggestion.title.contains("Vendor Billing and shop.example"),
            "{}",
            suggestion.title
        );
        assert!(
            suggestion.reason.contains("13 of 14"),
            "{}",
            suggestion.reason
        );
        assert!(suggestion.title.chars().count() <= MAX_TITLE_CHARS);
        assert!(suggestion.reason.chars().count() <= MAX_REASON_CHARS);
    }
}

#[test]
fn each_judgment_is_a_knob_with_the_mined_value() {
    let mut label = rule(
        Act::Label("Receipts".to_owned()),
        &[("billing@vendor.test", "Vendor Billing")],
    );
    label.skip_inbox = true;
    let values = knob_values(&built(&label).1);
    assert_eq!(values.get("label"), Some(&json!("Receipts")));
    assert_eq!(values.get("skipInbox"), Some(&json!(true)));

    let forward = rule(
        Act::Forward("books@accounting.example".to_owned()),
        &[("billing@vendor.test", "Vendor Billing")],
    );
    let values = knob_values(&built(&forward).1);
    assert_eq!(
        values.get("forwardTo"),
        Some(&json!("books@accounting.example"))
    );

    let mut task = rule(Act::Task, &[("billing@vendor.test", "Vendor Billing")]);
    let (_, program) = built(&task);
    let values = knob_values(&program);
    assert_eq!(
        values.get("assignee"),
        Some(&json!({ "$entity": { "type": "user", "id": OWNER } }))
    );
    assert!(!values.contains_key("project"));
    assert!(!program.code_steps()[0].source.contains("PROJECT"));

    task.project = Some("0190f4c4-0000-7000-8000-000000000001".to_owned());
    let (_, program) = built(&task);
    assert!(knob_values(&program).contains_key("project"));
    assert!(
        program.code_steps()[0]
            .source
            .contains("initiative: knobs.project")
    );
}

#[test]
fn the_code_carries_the_sender_check() {
    for rule in every_act() {
        let (_, program) = built(&rule);
        let source = &program.code_steps()[0].source;
        assert!(source.contains("function fromSenders("), "{:?}", rule.act);
        assert!(source.contains("fromSenders("), "{:?}", rule.act);
    }
}

#[test]
fn a_title_names_as_many_senders_as_fit() {
    let names = ["Ann", "Bo", "Cy", "Di", "Ed"];
    assert_eq!(
        fit(|who| format!("Archive {who} mail"), &names, 80),
        "Archive Ann, Bo, Cy and 2 others mail"
    );
    assert_eq!(
        fit(|who| format!("Archive {who} mail"), &names[..2], 80),
        "Archive Ann and Bo mail"
    );
    assert_eq!(
        fit(|who| format!("Archive {who} mail"), &names[..1], 80),
        "Archive Ann mail"
    );
    assert_eq!(
        fit(|who| format!("Archive {who} mail"), &names, 26),
        "Archive these senders mail"
    );
    assert_eq!(
        fit(|who| format!("Archive {who}"), &[], 80),
        "Archive these senders"
    );
}

#[test]
fn titles_and_descriptions_stay_true_when_a_value_changes_on_the_card() {
    let senders = [("billing@vendor.test", "Vendor Billing")];
    let (receipts, _) = built(&rule(Act::Label("Receipts".to_owned()), &senders));
    let (invoices, _) = built(&rule(Act::Label("Invoices".to_owned()), &senders));
    let (forward, _) = built(&rule(
        Act::Forward("books@accounting.example".to_owned()),
        &senders,
    ));
    for suggestion in [&receipts, &forward] {
        for text in [&suggestion.title, &suggestion.routine.description] {
            assert!(
                !text.contains("Receipts") && !text.contains("books@"),
                "{text}"
            );
        }
    }
    // The evidence still names what the person did.
    assert!(
        receipts.reason.contains("as Receipts"),
        "{}",
        receipts.reason
    );
    // Routines giving different labels stay different suggestions.
    assert_ne!(identity(&receipts.routine), identity(&invoices.routine));
    let (again, _) = built(&rule(
        Act::Label("receipts ".to_owned()),
        &[("other@vendor.test", "Other")],
    ));
    assert_eq!(identity(&receipts.routine), identity(&again.routine));
}
