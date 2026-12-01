use super::*;
use crate::domain::ports::DocumentUploadReadyService;
use crate::domain::upload_finalize::UploadReadyOutcome;

const DOCUMENT_ID: &str = "doc-1";
const VERSION_ID: i64 = 7;

fn owner() -> Owner {
    Owner::from_principal_str("macro|owner@example.com").unwrap()
}

fn attachment(file_type: &str) -> DocumentBasic {
    DocumentBasic {
        document_id: DOCUMENT_ID.to_string(),
        document_name: "report".to_string(),
        owner: owner(),
        file_type: Some(file_type.to_string()),
        sub_type: None,
        branched_from_id: None,
        branched_from_version_id: None,
        document_family_id: None,
        project_id: None,
        deleted_at: None,
    }
}

fn repo_with(file_type: &'static str, content: DocumentContent) -> MockDocumentRepo {
    let mut repo = make_mock_repo();
    repo.expect_get_basic_document()
        .returning(move |_| Box::pin(std::future::ready(Ok(attachment(file_type)))));
    repo.expect_get_persisted_document_content()
        .returning(move |_| Box::pin(std::future::ready(Ok(Some(content.clone())))));
    repo.expect_get_document_version_id()
        .returning(|_| Box::pin(std::future::ready(Ok((VERSION_ID, false)))));
    repo
}

async fn mark(repo: MockDocumentRepo, uploads: &RecordingUploadUrlPort) -> UploadReadyOutcome {
    let service = DocumentServiceImpl::new(
        repo,
        test_cloudfront_config(),
        sync_service_client::SyncServiceClient::new(
            "test-sync-key".to_string(),
            "http://sync-service.test".to_string(),
        ),
        uploads.clone(),
        TestTaskPropertiesPort,
        TestConnectionService::default(),
        TestEntityAccessManagementService::default(),
        TestForeignEntityService::default(),
        TestEventBroker::default(),
    );
    service.mark_upload_ready(DOCUMENT_ID).await.unwrap()
}

#[tokio::test]
async fn an_upload_in_storage_is_ready_at_once() {
    let mut repo = repo_with(
        "pdf",
        DocumentContent::pending_at(DocumentContentLocation::ObjectStorage),
    );
    repo.expect_set_document_content()
        .withf(|document_id, content| {
            document_id == DOCUMENT_ID
                && *content == DocumentContent::ready(DocumentContentLocation::ObjectStorage)
        })
        .times(1)
        .returning(|_, _| Box::pin(std::future::ready(Ok(()))));
    let uploads = RecordingUploadUrlPort {
        stored: true,
        ..Default::default()
    };

    assert_eq!(mark(repo, &uploads).await, UploadReadyOutcome::Ready);
    assert_eq!(
        *uploads.lookups.lock().unwrap(),
        [build_cloud_storage_bucket_document_key(
            &owner(),
            DOCUMENT_ID,
            VERSION_ID
        )],
        "it looks for the version the upload was signed for"
    );
}

#[tokio::test]
async fn an_editable_file_is_looked_up_at_its_latest_version() {
    let mut repo = make_mock_repo();
    repo.expect_get_basic_document()
        .returning(|_| Box::pin(std::future::ready(Ok(attachment("csv")))));
    repo.expect_get_persisted_document_content().returning(|_| {
        Box::pin(std::future::ready(Ok(Some(DocumentContent::pending_at(
            DocumentContentLocation::ObjectStorage,
        )))))
    });
    repo.expect_get_document_version_id().times(0);
    repo.expect_get_latest_document_version_id()
        .returning(|_| Box::pin(std::future::ready(Ok((VERSION_ID + 1, false)))));
    repo.expect_set_document_content()
        .times(1)
        .returning(|_, _| Box::pin(std::future::ready(Ok(()))));
    let uploads = RecordingUploadUrlPort {
        stored: true,
        ..Default::default()
    };

    assert_eq!(mark(repo, &uploads).await, UploadReadyOutcome::Ready);
    assert_eq!(
        *uploads.lookups.lock().unwrap(),
        [build_cloud_storage_bucket_document_key(
            &owner(),
            DOCUMENT_ID,
            VERSION_ID + 1
        )]
    );
}

#[tokio::test]
async fn an_upload_storage_does_not_hold_stays_pending() {
    let mut repo = repo_with(
        "png",
        DocumentContent::pending_at(DocumentContentLocation::ObjectStorage),
    );
    repo.expect_set_document_content().times(0);
    let uploads = RecordingUploadUrlPort::default();

    assert_eq!(mark(repo, &uploads).await, UploadReadyOutcome::NotUploaded);
    assert_eq!(uploads.lookups.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_document_the_finalizer_made_ready_is_left_alone() {
    let mut repo = repo_with(
        "pdf",
        DocumentContent::ready(DocumentContentLocation::ObjectStorage),
    );
    repo.expect_set_document_content().times(0);
    let uploads = RecordingUploadUrlPort {
        stored: true,
        ..Default::default()
    };

    assert_eq!(mark(repo, &uploads).await, UploadReadyOutcome::AlreadyReady);
    assert!(uploads.lookups.lock().unwrap().is_empty());
}

#[tokio::test]
async fn markdown_and_word_are_left_to_the_finalizer() {
    for file_type in ["md", "docx"] {
        let mut repo = make_mock_repo();
        repo.expect_get_basic_document()
            .returning(move |_| Box::pin(std::future::ready(Ok(attachment(file_type)))));
        repo.expect_set_document_content().times(0);
        let uploads = RecordingUploadUrlPort {
            stored: true,
            ..Default::default()
        };

        assert_eq!(
            mark(repo, &uploads).await,
            UploadReadyOutcome::LeftToFinalizer,
            "{file_type}"
        );
        assert!(uploads.lookups.lock().unwrap().is_empty(), "{file_type}");
    }
}
