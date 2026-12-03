use super::*;

#[tokio::test]
async fn notifications_resolve_the_stored_type_and_preserve_attribution() {
    for file_type in ["md", "spreadsheet"] {
        let mut repo = make_mock_repo();
        repo.expect_get_basic_document()
            .withf(|id| id == "doc-1")
            .return_once(move |_| {
                let mut document = task_document_context("doc-1");
                document.file_type = Some(file_type.to_string());
                Box::pin(std::future::ready(Ok(document)))
            });
        let (service, broker) = make_test_service_with_event_broker(repo);
        let actor = "bot|00000000-0000-0000-0000-00000000a1a1";
        let user = "macro|owner@example.com";

        service
            .publish_sync_content_updated(
                "doc-1",
                vec![crate::domain::events::DocumentSyncEditor {
                    agent_correlation_id: None,
                    actor: activity::Actor::try_from(actor.to_owned()).unwrap(),
                    on_behalf_of: Some(
                        macro_user_id::user_id::MacroUserIdStr::try_from(user.to_owned()).unwrap(),
                    ),
                }],
            )
            .await
            .unwrap();

        let published = broker.published();
        let events = published.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].key, "doc-1");
        assert_eq!(
            events[0].payload["event_type"],
            "document.sync_content_updated"
        );
        assert_eq!(events[0].payload["metadata"]["file_type"], file_type);
        let editor = &events[0].payload["metadata"]["editors"][0];
        assert_eq!(editor["actor"], actor);
        assert_eq!(editor["on_behalf_of"], user);
    }
}

#[tokio::test]
async fn missing_documents_do_not_publish_events() {
    let mut repo = make_mock_repo();
    repo.expect_get_basic_document().return_once(|_| {
        Box::pin(std::future::ready(Err(anyhow!(
            "no rows returned by a query that expected to return at least one row"
        ))))
    });
    let (service, broker) = make_test_service_with_event_broker(repo);
    let result = service
        .publish_sync_content_updated("missing", Vec::new())
        .await;
    assert!(matches!(result, Err(DocumentError::NotFound(_))));
    assert!(broker.published().lock().unwrap().is_empty());
}

#[tokio::test]
async fn notifications_surface_broker_failures() {
    let mut repo = make_mock_repo();
    repo.expect_get_basic_document()
        .return_once(|_| Box::pin(std::future::ready(Ok(task_document_context("doc-1")))));
    let (service, broker) =
        make_test_service_with_configured_event_broker(repo, TestEventBroker::failing());
    let result = service
        .publish_sync_content_updated("doc-1", Vec::new())
        .await;
    assert!(matches!(result, Err(DocumentError::Internal(_))));
    assert!(broker.published().lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_batch_of_editors_still_publishes_only_one_search_event() {
    let mut repo = make_mock_repo();
    repo.expect_get_basic_document()
        .return_once(|_| Box::pin(std::future::ready(Ok(task_document_context("doc-1")))));
    let (service, broker) = make_test_service_with_event_broker(repo);
    let editors = ["macro|alice@example.com", "macro|bob@example.com"]
        .into_iter()
        .map(|actor| crate::domain::events::DocumentSyncEditor {
            agent_correlation_id: None,
            actor: activity::Actor::try_from(actor.to_owned()).unwrap(),
            on_behalf_of: None,
        })
        .collect();
    service
        .publish_sync_content_updated("doc-1", editors)
        .await
        .unwrap();
    let published = broker.published();
    let events = published.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0].payload["metadata"]["editors"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[cfg(feature = "document_create")]
#[tokio::test]
async fn native_canvas_initialization_compensates_an_ambiguous_room_or_failed_ready_update() {
    for initialized in [false, true] {
        let mut repo = make_mock_repo();
        let mut sync = crate::domain::ports::sync::MockDocumentSyncPort::new();
        sync.expect_initialize_canvas()
            .withf(|id| id == "fresh-canvas")
            .times(1)
            .returning(move |_| {
                Box::pin(std::future::ready(if initialized {
                    Ok(())
                } else {
                    Err(anyhow!("connection lost after initialize"))
                }))
            });
        if initialized {
            repo.expect_set_document_content()
                .withf(|id, content| {
                    id == "fresh-canvas"
                        && content == &DocumentContent::ready(DocumentContentLocation::SyncService)
                })
                .times(1)
                .returning(|_, _| {
                    Box::pin(std::future::ready(Err(anyhow!("ready metadata failed"))))
                });
        }
        sync.expect_delete_document()
            .withf(|id| id == "fresh-canvas")
            .times(1)
            .returning(|_| Box::pin(std::future::ready(Ok(()))));
        let service = spreadsheet_test_service(repo, sync);
        assert!(
            DocumentCreationService::initialize_canvas(&service, "fresh-canvas")
                .await
                .is_err()
        );
    }
}

#[cfg(feature = "document_create")]
#[tokio::test]
async fn failed_creation_removes_sync_content_before_metadata_even_when_sync_fails() {
    for sync_fails in [false, true] {
        let mut sequence = mockall::Sequence::new();
        let mut repo = make_mock_repo();
        let mut sync = crate::domain::ports::sync::MockDocumentSyncPort::new();
        sync.expect_delete_document()
            .withf(|id| id == "rejected-task")
            .times(1)
            .in_sequence(&mut sequence)
            .returning(move |_| {
                Box::pin(std::future::ready(if sync_fails {
                    Err(anyhow!("sync unavailable"))
                } else {
                    Ok(())
                }))
            });
        repo.expect_delete_document_by_id()
            .withf(|id| id == "rejected-task")
            .times(1)
            .in_sequence(&mut sequence)
            .returning(|_| Box::pin(std::future::ready(Ok(()))));
        let service = spreadsheet_test_service(repo, sync);
        DocumentCreationService::cleanup_created_document(&service, "rejected-task").await;
    }
}
