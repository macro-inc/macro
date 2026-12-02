use serde_json::{Map, json};

use super::*;
use crate::{ProgramError, contract::CheckFile};

fn parent(sub_routines: serde_json::Value) -> RoutineProgram {
    RoutineProgram::from_task(&json!({
        "steps": [{
            "type": "code",
            "title": "Watch threads",
            "source": "export async function main({ subRoutines }: StepContext) { await subRoutines.check_replies.spawn({ inputs: { threadId: 't1' } }); }",
        }],
        "sub_routines": sub_routines,
    }))
    .unwrap()
}

fn check_replies() -> serde_json::Value {
    json!({
        "id": "check_replies",
        "name": "Check for thread replies",
        "appearance": { "icon": { "kind": "macro", "name": "mail" }, "color": "blue" },
        "trigger": { "type": "once", "after_minutes": 60 },
        "inputs": [
            { "name": "threadId", "type": "text", "description": "The thread to check" },
            { "name": "days", "type": "number", "value": 3 },
        ],
        "steps": [
            {
                "type": "code",
                "title": "Look for replies",
                "source": "export async function main({ inputs, knobs }: StepContext) { return { thread: inputs.threadId, days: inputs.days, label: knobs.label }; }",
                "knobs": [{ "type": "text", "name": "label", "label": "Label", "value": "Waiting" }],
            },
            { "type": "agent", "model": "m", "instructions": "Nudge the sender if nobody replied." },
        ],
    })
}

#[test]
fn a_definition_round_trips_and_validates() {
    let program = parent(json!([check_replies()]));
    program.validate().unwrap();
    let definition = &program.sub_routines[0];
    assert_eq!(definition.id.as_str(), "check_replies");
    assert_eq!(
        definition.trigger,
        SubRoutineTrigger::Once {
            after_minutes: Some(60)
        }
    );
    let stored = serde_json::to_value(&program).unwrap();
    assert_eq!(stored["sub_routines"][0], check_replies());
    // A program without any keeps its stored form.
    let plain = RoutineProgram::new(program.steps.clone());
    assert!(
        serde_json::to_value(&plain)
            .unwrap()
            .get("sub_routines")
            .is_none()
    );
}

#[test]
fn spawning_gives_each_input_its_value_or_default() {
    let program = parent(json!([check_replies()]));
    let definition = program.sub_routine("check_replies").unwrap();
    let given: Map<_, _> = [("threadId".to_owned(), json!("t1"))].into_iter().collect();
    let spawned = definition.spawn(&given).unwrap();
    spawned.validate().unwrap();
    assert_eq!(spawned.steps, definition.steps);
    assert!(spawned.sub_routines.is_empty());
    assert_eq!(
        serde_json::Value::Object(spawned.input_values()),
        json!({ "threadId": "t1", "days": 3 })
    );
}

#[test]
fn spawning_refuses_inputs_that_dont_fit() {
    let program = parent(json!([check_replies()]));
    let definition = program.sub_routine("check_replies").unwrap();
    let spawn = |given: serde_json::Value| {
        definition
            .spawn(given.as_object().unwrap())
            .unwrap_err()
            .to_string()
    };
    assert_eq!(
        spawn(json!({})),
        "sub-routine `check_replies` needs input `threadId`"
    );
    assert_eq!(
        spawn(json!({ "threadId": 4 })),
        "sub-routine `check_replies` input `threadId` must be text"
    );
    assert_eq!(
        spawn(json!({ "threadId": "t", "thread": "t" })),
        "sub-routine `check_replies` has no input `thread`"
    );
    assert_eq!(
        program.sub_routine("nope").unwrap_err().to_string(),
        "this routine defines no sub-routine `nope`; it defines: `check_replies`"
    );
}

#[test]
fn a_definitions_steps_follow_a_routines_rules() {
    let mut broken = check_replies();
    broken["steps"][0]["knobs"][0]["name"] = json!("unused");
    let error = parent(json!([broken])).validate().unwrap_err();
    assert_eq!(
        error.to_string(),
        "sub-routine `check_replies`: knob `unused` isn't used by the code; read it as `knobs.unused` or remove it"
    );

    let mut twice = check_replies();
    twice["name"] = json!("Again");
    assert_eq!(
        parent(json!([check_replies(), twice])).validate(),
        Err(ProgramError::DuplicateSubRoutine(
            SubRoutineId::try_from("check_replies".to_owned()).unwrap()
        ))
    );

    let mut blank = check_replies();
    blank["name"] = json!("  ");
    assert!(matches!(
        parent(json!([blank])).validate(),
        Err(ProgramError::SubRoutineName(_))
    ));

    let mut bad_default = check_replies();
    bad_default["inputs"][1]["value"] = json!("three");
    assert_eq!(
        parent(json!([bad_default]))
            .validate()
            .unwrap_err()
            .to_string(),
        "sub-routine `check_replies`: input `days` must be a number"
    );

    let mut no_schedule = check_replies();
    no_schedule["trigger"] = json!({ "type": "cron", "schedule": "", "timezone": "UTC" });
    assert!(matches!(
        parent(json!([no_schedule])).validate(),
        Err(ProgramError::SubRoutineSchedule(_))
    ));
}

#[test]
fn a_spawned_routine_needs_every_inputs_value() {
    let program = RoutineProgram::from_task(&json!({
        "steps": [{ "type": "agent", "model": "m", "instructions": "Check" }],
        "inputs": [{ "name": "threadId", "type": "text" }],
    }))
    .unwrap();
    assert_eq!(
        program.validate().unwrap_err().to_string(),
        "input `threadId` has no value"
    );
}

#[test]
fn ids_are_lowercase_identifiers() {
    assert!(SubRoutineId::try_from("check_replies".to_owned()).is_ok());
    assert!(SubRoutineId::try_from("CheckReplies".to_owned()).is_err());
    assert!(
        RoutineProgram::from_task(&json!({
            "steps": [],
            "sub_routines": [{ "id": "Bad id", "name": "x", "trigger": { "type": "once" }, "steps": [] }],
        }))
        .is_err()
    );
}

#[test]
fn sub_routine_code_is_checked_with_its_own_inputs_and_the_parent_types_each_spawn() {
    let mut program = parent(json!([check_replies()]));
    program.assign_step_ids();
    let files = program.check_files();
    let names: Vec<_> = files.iter().map(|file| file.name.as_str()).collect();
    assert_eq!(names, ["step_0.ts", "sub_check_replies_0.ts"]);
    let context = |file: &CheckFile| file.source.lines().rev().nth(1).unwrap().to_owned();
    assert_eq!(files[0].sub_routine, None);
    assert_eq!(
        context(&files[0]),
        "type StepContext = RoutineStepContext<{  }, {  }, {  }, { check_replies: RoutineSubRoutine<{ inputs: { threadId: string; days?: number } }> }>;"
    );
    assert_eq!(
        files[1].sub_routine.as_ref().map(SubRoutineId::as_str),
        Some("check_replies")
    );
    assert_eq!(files[1].index, 0);
    assert_eq!(files[1].title, "Look for replies");
    assert_eq!(
        context(&files[1]),
        "type StepContext = RoutineStepContext<{  }, { label: string }, { threadId: string; days: number }, {  }>;"
    );
    // Its steps are named within it.
    let Step::Code(step) = &program.sub_routines[0].steps[0] else {
        panic!("a code step");
    };
    assert_eq!(
        step.id.as_ref().map(ToString::to_string).as_deref(),
        Some("look_for_replies")
    );

    // A spawned routine is checked the same way its definition was.
    let spawned = program.sub_routines[0]
        .spawn(json!({ "threadId": "t" }).as_object().unwrap())
        .unwrap();
    let spawned_files = spawned.check_files();
    assert_eq!(context(&spawned_files[0]), context(&files[1]));
}

#[test]
fn inputs_with_defaults_may_be_left_out_of_a_spawn() {
    let mut optional = check_replies();
    optional["inputs"][0]["value"] = json!("t0");
    let files = parent(json!([optional])).check_files();
    assert!(files[0].source.contains(
        "check_replies: RoutineSubRoutine<{ inputs?: { threadId?: string; days?: number } }>"
    ));
}

#[test]
fn a_json_input_is_never_null() {
    let mut definition = check_replies();
    definition["inputs"] = json!([{ "name": "payload", "type": "json" }]);
    let program = parent(json!([definition]));
    let definition = program.sub_routine("check_replies").unwrap();
    // A stored null reads back as no value, so a spawn can't give one.
    assert_eq!(
        definition
            .spawn(json!({ "payload": null }).as_object().unwrap())
            .unwrap_err()
            .to_string(),
        "sub-routine `check_replies` input `payload` must be JSON other than null"
    );
    let spawned = definition
        .spawn(json!({ "payload": { "a": [1] } }).as_object().unwrap())
        .unwrap();
    // What it was given survives being stored and read back.
    let stored = RoutineProgram::from_task(&serde_json::to_value(&spawned).unwrap()).unwrap();
    stored.validate().unwrap();
    assert_eq!(
        serde_json::Value::Object(stored.input_values()),
        json!({ "payload": { "a": [1] } })
    );
}

#[test]
fn a_routine_and_its_sub_routines_hold_at_most_the_checkers_code_steps() {
    let code = |n: usize| -> Vec<serde_json::Value> {
        (0..n)
            .map(|i| {
                json!({
                    "type": "code",
                    "title": format!("Step {i}"),
                    "source": "export async function main() {}",
                })
            })
            .collect()
    };
    let program = |parent: usize, each: usize| {
        let definitions: Vec<_> = (0..2)
            .map(|d| {
                let mut definition = check_replies();
                definition["id"] = json!(format!("child_{d}"));
                definition["steps"] = json!(code(each));
                definition
            })
            .collect();
        RoutineProgram::from_task(&json!({ "steps": code(parent), "sub_routines": definitions }))
            .unwrap()
    };
    program(20, 10).validate().unwrap();
    assert_eq!(
        program(21, 10).validate().unwrap_err(),
        ProgramError::TooManyCodeSteps
    );
}
