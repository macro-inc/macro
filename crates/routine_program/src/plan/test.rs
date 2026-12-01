use serde_json::json;

use super::*;

#[test]
fn agent_summary_fields_are_flat_and_zero_is_recorded() {
    let value = json!({
        "path": "0", "kind": "agent", "reply": "No updates needed.", "tool_calls": 2, "changes": 0
    });
    let record: StepRecord = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(record).unwrap(), value);
}

#[test]
fn records_serialize_flat_with_their_kind() {
    let record = StepRecord {
        path: StepPath::root(1),
        duration_ms: None,
        result: StepResult::Agent {
            error: Some("boom".into()),
            reply: None,
            tool_calls: None,
            changes: None,
        },
    };
    let value = serde_json::to_value(&record).unwrap();
    assert_eq!(
        value,
        json!({ "path": "1", "kind": "agent", "error": "boom" })
    );
    assert_eq!(serde_json::from_value::<StepRecord>(value).unwrap(), record);

    // A step's output is recorded beside it, and records from before outputs
    // still read.
    let code = StepRecord {
        path: StepPath::root(0),
        duration_ms: Some(20),
        result: StepResult::Code {
            calls: vec![CallRecord {
                operation: "email.createLabel".into(),
                label: "Create label".into(),
                write: true,
                status: CallStatus::Failed,
                started_ms: 2,
                duration_ms: Some(9),
                error: Some(CallError {
                    status: Some(409),
                    code: None,
                    message: Some("Label exists".into()),
                }),
            }],
            calls_truncated: true,
            tally: Some(CallTally {
                reads: 130,
                writes: 1,
                failed: 1,
            }),
            waited_ms: None,
            output: Some(json!({ "count": 2 })),
            error: None,
        },
    };
    let value = serde_json::to_value(&code).unwrap();
    assert_eq!(
        value,
        json!({
            "path": "0", "duration_ms": 20, "kind": "code", "calls_truncated": true,
            "tally": { "reads": 130, "writes": 1, "failed": 1 },
            "calls": [{
                "operation": "email.createLabel", "label": "Create label", "write": true,
                "status": "failed", "started_ms": 2, "duration_ms": 9,
                "error": { "status": 409, "message": "Label exists" }
            }],
            "output": { "count": 2 }
        })
    );
    assert_eq!(serde_json::from_value::<StepRecord>(value).unwrap(), code);
}

#[test]
fn old_code_records_keep_their_wire_shape() {
    let old = json!({
        "path": "0", "kind": "code",
        "calls": [{
            "operation": "email.createLabel", "label": "Create label", "write": true,
            "status": "failed", "started_ms": 2
        }]
    });
    let record: StepRecord = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(serde_json::to_value(record).unwrap(), old);
}
