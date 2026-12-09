use super::*;

struct Fake;

impl BodySource for Fake {
    async fn task_body(&self, id: &str) -> Result<String> {
        match id {
            "unavailable" => anyhow::bail!("fake retrieval failure"),
            "title-only" => Ok("  ".into()),
            _ => Ok(" task description ".into()),
        }
    }
}

impl SensitivityScreen for Fake {
    async fn is_sensitive(&self, title: &str, _body: &str) -> bool {
        title == "sensitive"
    }
}

fn row(id: &str) -> CandidateRow {
    CandidateRow {
        id: id.into(),
        title: id.into(),
        owner: "redacted".into(),
        properties: serde_json::json!([]),
    }
}

#[tokio::test]
async fn recency_mode_screens_and_caps_both_sets() {
    let tasks = pull_screened(
        &Fake,
        &Fake,
        vec![
            row("title-only"),
            row("with-body"),
            row("sensitive"),
            row("unavailable"),
            row("another"),
        ],
        1,
        NonZeroUsize::MIN,
    )
    .await;

    assert_eq!(tasks.dropped, 2);
    assert_eq!(tasks.title_only.len(), 1);
    assert_eq!(tasks.title_only[0].id, "title-only");
    assert_eq!(tasks.with_body.len(), 1);
    assert_eq!(tasks.with_body[0].id, "with-body");
    assert_eq!(tasks.with_body[0].body, "task description");
}

#[tokio::test]
async fn explicit_mode_keeps_vetted_tasks_even_without_lexical_content() {
    let tasks = pull_explicit(
        &Fake,
        vec![row("sensitive"), row("unavailable")],
        NonZeroUsize::MIN,
    )
    .await;
    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[0].id, "sensitive");
    assert_eq!(tasks[1].id, "unavailable");
    assert!(tasks[1].body.is_empty());
}
