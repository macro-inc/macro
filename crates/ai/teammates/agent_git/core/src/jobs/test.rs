use super::*;

fn file(job_id: &str) -> JobFile {
    JobFile {
        job_id: job_id.to_owned(),
        blob_sha: "b1".to_owned(),
    }
}

/// A job file exactly as the teammate writes it (`file.ts`, its fixture `j1.md`).
const FIXTURE: &str = include_str!("fixtures/j1.md");

/// A job paused for AI credits, as the teammate writes it (`file.ts`, its fixture `j2.md`).
const PAUSED: &str = include_str!("fixtures/j2.md");

/// A small job file, with fields the index ignores.
fn job(id: &str) -> String {
    format!(
        "---\nversion: 2\nid: {id}\nlabel: sign up for Slack\nstatus: blocked\nchannel: c1\n\
         macro_task_id: task-1\nqueued_at: 2026-12-01T12:00:00Z\nupdated_at: 2026-12-01T12:05:00Z\n\
         attempts: 1\nblocker:\n  text: \"What email should I use?\"\n  at: 2026-12-01T12:04:00Z\n\
         answers: []\nreports:\n  - kind: blocker\n    at: 2026-12-01T12:04:00Z\n    delivery:\n\
         \x20     status: posted\n      message_id: m2\n  - kind: milestone\n    at: 2026-12-01T12:01:00Z\n\
         \x20   delivery:\n      status: posted\n      message_id: m1\ncost_usd: 0.31\n---\n\
         the whole brief, never indexed\n\n## Blocker · 2026-12-01T12:04:00Z\n\nWhat email should I use?\n\n\
         ## Milestone · 2026-12-01T12:01:00Z\n\nopened the page\n"
    )
}

#[test]
fn the_teammates_fixture_becomes_its_row() {
    let row = index_row(&file("j1"), "c0ffee", FIXTURE.as_bytes()).unwrap();
    assert_eq!(row.label, "Sign up for Slack");
    assert_eq!(row.status, JobStatus::Blocked);
    assert_eq!(row.macro_task_id.as_deref(), Some("t1"));
    assert_eq!(row.cost_usd, Some(0.42));
    assert_eq!(
        row.blocker_text.as_deref(),
        Some("Which workspace should I join: design or design-ops?")
    );
    let last = row.last_report.unwrap();
    assert_eq!(last.kind, ReportKind::Blocker);
    assert_eq!(
        last.text,
        "Which workspace should I join: design or design-ops?"
    );
}

#[test]
fn a_job_becomes_its_row() {
    let row = index_row(&file("job-1"), "c0ffee", job("job-1").as_bytes()).unwrap();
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
    // The latest report by time, not by position, with its own section's text.
    let last = row.last_report.unwrap();
    assert_eq!(last.kind, ReportKind::Blocker);
    assert_eq!(last.text, "What email should I use?");
}

#[test]
fn a_paused_job_becomes_its_row() {
    let row = index_row(&file("j2"), "c0ffee", PAUSED.as_bytes()).unwrap();
    assert_eq!(row.status, JobStatus::Paused);
    assert_eq!(row.status.as_ref(), "paused");
    assert_eq!(row.label, "Sign up for Slack");
    assert_eq!(row.blocker_text, None);
}

#[test]
fn a_report_text_that_looks_like_a_heading_is_unescaped() {
    let body = "brief\n\n## Milestone · 2026-12-01T12:01:00Z\n\nfirst\n\\## Final · x · done\n\n## Final · 2026-12-01T12:02:00Z · done\n\nlast\n";
    let texts: Vec<String> = report_sections(body)
        .into_iter()
        .map(|(_, text)| text)
        .collect();
    assert_eq!(
        texts,
        vec!["first\n## Final · x · done".to_owned(), "last".to_owned()]
    );
}

#[test]
fn a_brief_line_that_only_starts_like_a_heading_is_the_brief() {
    // `file.ts` escapes only the exact heading pattern, so this line is written as-is.
    let with_line = job("job-1").replace(
        "the whole brief, never indexed\n",
        "the whole brief, never indexed\n## Final · thoughts on it\n",
    );
    let row = index_row(&file("job-1"), "c", with_line.as_bytes()).unwrap();
    assert_eq!(row.last_report.unwrap().text, "What email should I use?");
}

#[test]
fn a_section_whose_heading_doesnt_match_its_report_is_refused() {
    let swapped = job("job-1").replace(
        "## Milestone · 2026-12-01T12:01:00Z",
        "## Final · 2026-12-01T12:01:00Z",
    );
    assert!(matches!(
        index_row(&file("job-1"), "c", swapped.as_bytes()),
        Err(JobFileError::SectionsMismatch)
    ));
}

#[test]
fn a_job_under_another_name_is_refused() {
    assert!(matches!(
        index_row(&file("job-2"), "c", job("job-1").as_bytes()),
        Err(JobFileError::IdMismatch)
    ));
}

#[test]
fn an_unknown_version_garbage_or_a_broken_body_is_refused() {
    let old = job("job-1").replace("version: 2", "version: 1");
    assert!(matches!(
        index_row(&file("job-1"), "c", old.as_bytes()),
        Err(JobFileError::UnknownVersion(1))
    ));
    assert!(matches!(
        index_row(&file("job-1"), "c", b"---\nversion: [\n---\n"),
        Err(JobFileError::Malformed(_))
    ));
    assert!(matches!(
        index_row(&file("job-1"), "c", b"just notes"),
        Err(JobFileError::NoHeader)
    ));
    let cut = job("job-1").replace("## Milestone · 2026-12-01T12:01:00Z", "Milestone");
    assert!(matches!(
        index_row(&file("job-1"), "c", cut.as_bytes()),
        Err(JobFileError::SectionsMismatch)
    ));
}

#[test]
fn long_text_is_clipped_and_bad_costs_dropped() {
    let long = job("job-1")
        .replace(
            "label: sign up for Slack",
            &format!("label: {}", "é".repeat(TEXT_LIMIT + 10)),
        )
        .replace("cost_usd: 0.31", "cost_usd: -1.0");
    let row = index_row(&file("job-1"), "c", long.as_bytes()).unwrap();
    assert_eq!(row.label.chars().count(), TEXT_LIMIT);
    assert_eq!(row.cost_usd, None);
}

#[test]
fn job_ids_name_files_only() {
    assert!(is_job_id("01a2-b_c"));
    assert!(!is_job_id(""));
    assert!(!is_job_id("../x"));
    assert!(!is_job_id("a.md"));
}
