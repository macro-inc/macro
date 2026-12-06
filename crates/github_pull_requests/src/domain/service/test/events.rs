use super::*;

#[derive(Clone)]
struct RecordingPublisher {
    events: Arc<Mutex<Vec<crate::domain::events::GithubPullRequestUpdated>>>,
    rows: StubPullRequestRows,
    fail: bool,
}
impl crate::domain::ports::GithubPullRequestEventPublisher for RecordingPublisher {
    fn publish_updated(
        &self,
        update: crate::domain::events::GithubPullRequestUpdated,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<(), rootcause::Report>> + Send + '_>> {
        Box::pin(async move {
            assert!(
                self.rows
                    .rows()
                    .iter()
                    .any(|row| row.github_key == update.github_key),
                "publish only after typed row persistence"
            );
            self.events.lock().unwrap().push(update);
            if self.fail {
                Err(rootcause::report!("broker unavailable"))
            } else {
                Ok(())
            }
        })
    }
}

#[tokio::test]
async fn publishes_only_changed_records_after_storage_and_coalesces_refresh() {
    let foreign = StubForeignEntityService::default();
    let rows = StubPullRequestRows::default();
    let events = Arc::new(Mutex::new(Vec::new()));
    let service = service(&foreign, &rows).with_event_publisher(RecordingPublisher {
        events: events.clone(),
        rows: rows.clone(),
        fail: false,
    });
    let open = pull_request(GithubPullRequestStatus::Open);
    let personal = service
        .upsert_pull_request(UpsertGithubPullRequest {
            pull_request: open.clone(),
            stored_for: user(),
        })
        .await
        .unwrap();
    let shared = service
        .upsert_pull_request(UpsertGithubPullRequest {
            pull_request: open.clone(),
            stored_for: team(),
        })
        .await
        .unwrap();
    assert_eq!(events.lock().unwrap().len(), 2);
    service
        .upsert_pull_request(UpsertGithubPullRequest {
            pull_request: open.clone(),
            stored_for: user(),
        })
        .await
        .unwrap();
    service.refresh_pull_request(&open).await.unwrap();
    assert_eq!(
        events.lock().unwrap().len(),
        2,
        "unchanged enrichments must not generate traffic"
    );

    service
        .refresh_pull_request(&pull_request(GithubPullRequestStatus::Merged))
        .await
        .unwrap();
    let events = events.lock().unwrap();
    assert_eq!(events.len(), 3, "one fact per refresh, not per source");
    assert_eq!(events[2].github_key, GITHUB_KEY);
    assert_eq!(
        events[2].foreign_entity_ids,
        vec![personal.foreign_entity.id, shared.foreign_entity.id]
    );
}

#[tokio::test]
async fn successful_retry_publishes_records_committed_by_a_partial_refresh() {
    for failed_record_first in [true, false] {
        let open = pull_request(GithubPullRequestStatus::Open)
            .foreign_entity_metadata(None)
            .unwrap();
        let failed = stored_record(&team(), open.clone());
        let successful = stored_record(&user(), open.clone());
        let records = if failed_record_first {
            vec![failed.clone(), successful.clone()]
        } else {
            vec![successful.clone(), failed.clone()]
        };
        let expected_ids = records.iter().map(|record| record.id).collect::<Vec<_>>();
        let foreign = StubForeignEntityService::with_records(records);
        foreign.state.lock().unwrap().failing_patches = vec![failed.id];
        let rows = StubPullRequestRows::default();
        let original_row = GithubPullRequestRow::from_metadata(&open).unwrap();
        rows.rows.lock().unwrap().push(original_row.clone());
        let events = Arc::new(Mutex::new(Vec::new()));
        let service = service(&foreign, &rows).with_event_publisher(RecordingPublisher {
            events: events.clone(),
            rows: rows.clone(),
            fail: false,
        });
        let closed = pull_request(GithubPullRequestStatus::Closed);

        assert!(service.refresh_pull_request(&closed).await.is_err());
        assert_eq!(foreign.patches().len(), 2);
        assert_eq!(rows.rows(), vec![original_row]);
        assert!(events.lock().unwrap().is_empty());
        assert_eq!(
            foreign
                .records()
                .iter()
                .find(|record| record.id == successful.id)
                .unwrap()
                .metadata["status"],
            "closed"
        );

        foreign.state.lock().unwrap().failing_patches.clear();
        service.refresh_pull_request(&closed).await.unwrap();
        assert_eq!(rows.rows()[0].status, Some(GithubPullRequestStatus::Closed));
        {
            let events = events.lock().unwrap();
            assert_eq!(events.len(), 1);
            assert_eq!(events[0].github_key, GITHUB_KEY);
            assert_eq!(events[0].foreign_entity_ids, expected_ids);
        }

        service.refresh_pull_request(&closed).await.unwrap();
        assert_eq!(events.lock().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn failed_publication_does_not_report_a_committed_write_as_failed() {
    let foreign = StubForeignEntityService::default();
    let rows = StubPullRequestRows::default();
    let service = service(&foreign, &rows).with_event_publisher(RecordingPublisher {
        events: Arc::default(),
        rows: rows.clone(),
        fail: true,
    });
    let saved = service
        .upsert_pull_request(UpsertGithubPullRequest {
            pull_request: pull_request(GithubPullRequestStatus::Open),
            stored_for: user(),
        })
        .await
        .unwrap();
    assert_eq!(foreign.records()[0].id, saved.foreign_entity.id);
}

#[tokio::test]
async fn stack_changes_publish_after_storage_without_per_source_member_fanout() {
    use crate::domain::models::{
        CodeReviewStack, CodeReviewStackItem, CodeReviewStackSource, CodeReviewStackStatus,
        GithubPullRequestStackUpdate,
    };
    let member_key = "macro/app/pull/8";
    let mut member = stored_record(&team(), serde_json::json!({"status": "open"}));
    member.foreign_entity_id = member_key.into();
    let foreign = StubForeignEntityService::with_records(vec![member.clone()]);
    let rows = StubPullRequestRows::default();
    let mut member_row = GithubPullRequestRow::from_metadata(
        &pull_request(GithubPullRequestStatus::Open)
            .foreign_entity_metadata(None)
            .unwrap(),
    )
    .unwrap();
    rows.rows.lock().unwrap().push(member_row.clone());
    member_row.github_key = member_key.into();
    member_row.number = 8;
    rows.rows.lock().unwrap().push(member_row);
    let events = Arc::new(Mutex::new(Vec::new()));
    let service = service(&foreign, &rows).with_event_publisher(RecordingPublisher {
        events: events.clone(),
        rows: rows.clone(),
        fail: false,
    });
    let stack = CodeReviewStack {
        id: "native".into(),
        source: CodeReviewStackSource::ProviderNative,
        position: 1,
        items: vec![CodeReviewStackItem {
            provider_id: "8".into(),
            macro_pr_id: None,
            number: 8,
            title: "Member".into(),
            status: CodeReviewStackStatus::Open,
            url: "https://github.com/macro/app/pull/8".into(),
        }],
    };
    let update = GithubPullRequestStackUpdate {
        github_key: GITHUB_KEY.into(),
        stack: Some(stack),
    };
    assert!(
        service
            .stored_stacks(99, &vec![GITHUB_KEY.into(); 1001])
            .await
            .is_err()
    );
    assert!(
        service
            .update_stacks(99, &vec![update.clone(); 2001])
            .await
            .is_err()
    );
    assert!(events.lock().unwrap().is_empty());
    rows.stack_changes
        .lock()
        .unwrap()
        .insert(GITHUB_KEY.into(), vec![]);
    service
        .update_stacks(99, std::slice::from_ref(&update))
        .await
        .unwrap();
    assert!(events.lock().unwrap().is_empty());
    rows.stack_changes
        .lock()
        .unwrap()
        .insert(GITHUB_KEY.into(), vec![member.id]);
    service
        .update_stacks(99, std::slice::from_ref(&update))
        .await
        .unwrap();
    assert_eq!(
        events.lock().unwrap()[0].foreign_entity_ids,
        vec![member.id]
    );
    events.lock().unwrap().clear();
    rows.stacks
        .lock()
        .unwrap()
        .insert(GITHUB_KEY.into(), update.stack);
    service
        .upsert_pull_request(UpsertGithubPullRequest {
            pull_request: pull_request(GithubPullRequestStatus::Open),
            stored_for: team(),
        })
        .await
        .unwrap();
    let published = events.lock().unwrap();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].github_key, GITHUB_KEY);
}

#[tokio::test]
async fn new_source_still_succeeds_and_publishes_when_stack_read_fails() {
    let foreign = StubForeignEntityService::default();
    let rows = StubPullRequestRows::default();
    *rows.fail_stack_read.lock().unwrap() = true;
    let events = Arc::new(Mutex::new(Vec::new()));
    let service = service(&foreign, &rows).with_event_publisher(RecordingPublisher {
        events: events.clone(),
        rows: rows.clone(),
        fail: false,
    });
    let saved = service
        .upsert_pull_request(UpsertGithubPullRequest {
            pull_request: pull_request(GithubPullRequestStatus::Open),
            stored_for: user(),
        })
        .await
        .unwrap();
    assert_eq!(foreign.records()[0].id, saved.foreign_entity.id);
    let events = events.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].foreign_entity_ids, vec![saved.foreign_entity.id]);
}

#[tokio::test]
async fn ordinary_refresh_does_not_initialize_or_publish_threads() {
    let foreign = StubForeignEntityService::default();
    let rows = StubPullRequestRows::default();
    let events = Arc::new(Mutex::new(Vec::new()));
    let service = service(&foreign, &rows).with_event_publisher(RecordingPublisher {
        events: events.clone(),
        rows: rows.clone(),
        fail: false,
    });
    let mut open = pull_request(GithubPullRequestStatus::Open);
    let _personal = service
        .upsert_pull_request(UpsertGithubPullRequest {
            pull_request: open.clone(),
            stored_for: user(),
        })
        .await
        .unwrap();
    let _shared = service
        .upsert_pull_request(UpsertGithubPullRequest {
            pull_request: open.clone(),
            stored_for: team(),
        })
        .await
        .unwrap();
    events.lock().unwrap().clear();
    open.review_threads = Some(Vec::new());
    open.comments = Some(Vec::new());
    service.refresh_pull_request(&open).await.unwrap();
    assert!(rows.rows()[0].review_threads.is_none());
    events.lock().unwrap().clear();
    service.refresh_pull_request(&open).await.unwrap();
    let published = events.lock().unwrap();
    assert!(published.is_empty());
    assert!(rows.rows()[0].review_threads.is_none());
    assert!(
        !foreign.records()[0]
            .metadata
            .as_object()
            .unwrap()
            .contains_key("reviewThreads")
    );
}

#[tokio::test]
async fn review_thread_publication_reports_failure_and_skips_unchanged_content() {
    let foreign = StubForeignEntityService::default();
    let rows = StubPullRequestRows::default();
    let saved = service(&foreign, &rows)
        .upsert_pull_request(UpsertGithubPullRequest {
            pull_request: pull_request(GithubPullRequestStatus::Open),
            stored_for: user(),
        })
        .await
        .unwrap();
    rows.review_thread_changes
        .lock()
        .unwrap()
        .insert(GITHUB_KEY.into(), vec![saved.foreign_entity.id]);
    let events = Arc::new(Mutex::new(Vec::new()));
    let failing = service(&foreign, &rows).with_event_publisher(RecordingPublisher {
        events: events.clone(),
        rows: rows.clone(),
        fail: true,
    });
    assert!(
        failing
            .store_review_threads(
                42,
                7,
                123,
                &crate::domain::models::GithubPullRequestReviewThreads::new(
                    (42).try_into().unwrap(),
                    (&[]).to_vec(),
                    (&[]).to_vec()
                )
                .unwrap(),
                Utc::now()
            )
            .await
            .is_err()
    );
    assert_eq!(events.lock().unwrap().len(), 1);

    // No durable retry exists; an unchanged next fetch does not republish.
    rows.review_thread_changes.lock().unwrap().clear();
    let next = service(&foreign, &rows).with_event_publisher(RecordingPublisher {
        events: events.clone(),
        rows: rows.clone(),
        fail: false,
    });
    assert!(
        !next
            .store_review_threads(
                42,
                7,
                123,
                &crate::domain::models::GithubPullRequestReviewThreads::new(
                    (42).try_into().unwrap(),
                    (&[]).to_vec(),
                    (&[]).to_vec()
                )
                .unwrap(),
                Utc::now()
            )
            .await
            .unwrap()
    );
    assert_eq!(events.lock().unwrap().len(), 1);
}
