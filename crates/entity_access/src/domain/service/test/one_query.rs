//! A service for one read-only request reads each document's access once.

use super::*;

#[tokio::test]
async fn one_query_reads_documents_once_for_permissions_and_receipts() {
    let repo = MockRepo::new().with_document_access(AccessLevel::Edit);
    let batches = repo.documents_access_calls.clone();
    let service = EntityAccessServiceImpl::new(repo).for_one_query();
    let user_id = test_user_id();
    let first = Uuid::new_v4().to_string();
    let second = Uuid::new_v4().to_string();
    let entities = [
        entity(EntityType::Document, &first),
        entity(EntityType::Document, &second),
    ];
    let document_ids = [first.clone(), second.clone()];

    // As a stream page's permission and property loaders run: at once.
    let (permissions, receipts) = futures::join!(
        service.get_entity_permissions(&user_id, None, &entities),
        service.generate_document_view_access_receipts(&user_id, &document_ids),
    );

    for permission in permissions {
        assert_eq!(permission.unwrap(), level(AccessLevel::Edit));
    }
    let receipts = receipts.unwrap();
    assert!(receipts.contains_key(&first) && receipts.contains_key(&second));
    assert_eq!(batches.load(Ordering::SeqCst), 1);

    // A later batch reads only the documents not read yet.
    let third = Uuid::new_v4().to_string();
    let receipts = service
        .generate_document_view_access_receipts(&user_id, &[first, third.clone()])
        .await
        .unwrap();
    assert_eq!(receipts.len(), 2);
    assert!(receipts.contains_key(&third));
    assert_eq!(batches.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_shared_service_reads_documents_for_every_batch() {
    let repo = MockRepo::new().with_document_access(AccessLevel::Edit);
    let batches = repo.documents_access_calls.clone();
    let service = EntityAccessServiceImpl::new(repo);
    let user_id = test_user_id();
    let document_ids = [Uuid::new_v4().to_string()];

    for _ in 0..2 {
        service
            .generate_document_view_access_receipts(&user_id, &document_ids)
            .await
            .unwrap();
    }

    assert_eq!(batches.load(Ordering::SeqCst), 2);
}
