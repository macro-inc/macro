use super::*;

fn file(job_id: &str) -> DigestFile {
    DigestFile {
        job_id: job_id.to_owned(),
        blob_sha: "b1".to_owned(),
    }
}

/// A digest as the teammate writes it (`digest.ts`), with fields the index ignores.
fn digest(id: &str) -> serde_json::Value {
    serde_json::json!({
        "version": 1,
        "id": id,
        "label": "sign up for Slack",
        "request": "the whole task text, never indexed",
        "asker": { "channelId": "c1" },
        "status": "blocked",
        "queuedAt": "2026-12-01T12:00:00Z",
        "updatedAt": "2026-12-01T12:05:00Z",
        "attempts": 1,
        "blocker": { "text": "What email should I use?", "at": "2026-12-01T12:04:00Z" },
        "answers": [],
        "reports": [
            { "kind": "blocker", "text": "What email should I use?", "at": "2026-12-01T12:04:00Z",
              "delivery": { "status": "posted", "messageId": "m2" } },
            { "kind": "milestone", "text": "opened the page", "at": "2026-12-01T12:01:00Z",
              "delivery": { "status": "posted", "messageId": "m1" } }
        ],
        "costUsd": 0.31,
        "macroTaskId": "task-1"
    })
}

#[test]
fn a_digest_becomes_its_row() {
    let bytes = serde_json::to_vec(&digest("job-1")).unwrap();
    let row = index_row(&file("job-1"), "c0ffee", &bytes).unwrap();
    assert_eq!(row.job_id, "job-1");
    assert_eq!(row.status, JobStatus::Blocked);
    assert_eq!(row.status.as_ref(), "blocked");
    assert_eq!(
        row.blocker_text.as_deref(),
        Some("What email should I use?")
    );
    assert_eq!(row.commit_sha, "c0ffee");
    assert_eq!(row.macro_task_id.as_deref(), Some("task-1"));
    assert_eq!(row.cost_usd, Some(0.31));
    // The latest report by time, not by position.
    let last = row.last_report.unwrap();
    assert_eq!(last.kind, ReportKind::Blocker);
    assert_eq!(last.text, "What email should I use?");
}

#[test]
fn a_digest_under_another_name_is_refused() {
    let bytes = serde_json::to_vec(&digest("job-1")).unwrap();
    assert!(matches!(
        index_row(&file("job-2"), "c", &bytes),
        Err(DigestError::IdMismatch)
    ));
}

#[test]
fn an_unknown_version_or_garbage_is_refused() {
    let mut value = digest("job-1");
    value["version"] = serde_json::json!(2);
    let bytes = serde_json::to_vec(&value).unwrap();
    assert!(matches!(
        index_row(&file("job-1"), "c", &bytes),
        Err(DigestError::UnknownVersion(2))
    ));
    assert!(matches!(
        index_row(&file("job-1"), "c", b"{\"version\": "),
        Err(DigestError::Malformed(_))
    ));
}

#[test]
fn long_text_is_clipped_and_bad_costs_dropped() {
    let mut value = digest("job-1");
    value["label"] = serde_json::json!("é".repeat(TEXT_LIMIT + 10));
    value["costUsd"] = serde_json::json!(-1.0);
    let bytes = serde_json::to_vec(&value).unwrap();
    let row = index_row(&file("job-1"), "c", &bytes).unwrap();
    assert_eq!(row.label.chars().count(), TEXT_LIMIT);
    assert_eq!(row.cost_usd, None);
}

#[test]
fn job_ids_name_files_only() {
    assert!(is_job_id("01a2-b_c"));
    assert!(!is_job_id(""));
    assert!(!is_job_id("../x"));
    assert!(!is_job_id("a.json"));
}
