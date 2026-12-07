use super::*;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::{Pool, Postgres};

#[sqlx::test(fixtures(path = "../../../fixtures", scripts("document_preview")))]
async fn test_batch_get_document_preview_v2(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let document_ids = vec![
        "document-one".to_string(),
        "document-two".to_string(),
        "non-existent-doc".to_string(),
        "document-trashed".to_string(),
    ];

    let results = batch_get_document_preview_v2(&pool, &document_ids, None).await?;

    assert_eq!(results.len(), 4);

    match &results[0] {
        DocumentPreviewV2::Found(data) => {
            assert_eq!(data.document_id, "document-one");
            assert_eq!(data.document_name, "test_document_name");
            assert_eq!(data.file_type, Some("pdf".to_string()));
        }
        _ => panic!("Expected Access variant for document-one"),
    }

    match &results[1] {
        DocumentPreviewV2::Found(data) => {
            assert_eq!(data.document_id, "document-two");
            assert_eq!(data.document_name, "test_document_name");
            assert_eq!(data.file_type, Some("pdf".to_string()));
        }
        _ => panic!("Expected Found variant for document-two"),
    }

    match &results[2] {
        DocumentPreviewV2::DoesNotExist(data) => {
            assert_eq!(data.document_id, "non-existent-doc");
        }
        _ => panic!("Expected DoesNotExist variant for non-existent-doc"),
    }

    match &results[3] {
        DocumentPreviewV2::DoesNotExist(data) => {
            assert_eq!(data.document_id, "document-trashed");
        }
        _ => panic!("Expected DoesNotExist variant for document-trashed"),
    }

    Ok(())
}

#[sqlx::test(fixtures(path = "../../../fixtures", scripts("document_preview")))]
async fn test_trashed_document_previews_only_for_its_owner(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let owner = MacroUserIdStr::try_from(
        sqlx::query_scalar!(r#"SELECT owner FROM "Document" WHERE id = 'document-trashed'"#)
            .fetch_one(&pool)
            .await?,
    )?;
    let other = MacroUserIdStr::try_from(
        sqlx::query_scalar!(r#"SELECT owner FROM "Document" WHERE id = 'document-two'"#)
            .fetch_one(&pool)
            .await?,
    )?;
    let document_ids = vec!["document-trashed".to_string()];

    let for_owner = batch_get_document_preview_v2(&pool, &document_ids, Some(&owner)).await?;
    match &for_owner[0] {
        DocumentPreviewV2::Found(data) => {
            assert_eq!(data.document_name, "trashed_document_name");
        }
        _ => panic!("Expected the owner to see their trashed document"),
    }

    let for_other = batch_get_document_preview_v2(&pool, &document_ids, Some(&other)).await?;
    assert!(matches!(
        &for_other[0],
        DocumentPreviewV2::DoesNotExist(data) if data.document_id == "document-trashed"
    ));

    Ok(())
}

#[sqlx::test(fixtures(path = "../../../fixtures", scripts("document_preview")))]
async fn custom_completed_status_reaches_document_projections(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use shared_types::{
        document::{BasicDocumentSubType, DocumentPreviewDataSubType},
        item::Item,
    };
    use uuid::Uuid;

    let owner =
        sqlx::query_scalar!(r#"SELECT owner FROM "Document" WHERE id = 'document-trashed'"#)
            .fetch_one(&pool)
            .await?;
    let viewer = MacroUserIdStr::try_from(owner.clone())?;
    let option_id = Uuid::from_u128(0x99);
    sqlx::query!(
        "INSERT INTO property_options (id, property_definition_id, string_value, status_category) VALUES ($1, $2, 'Finished', 'completed')",
        option_id,
        SystemPropertyKey::STATUS_UUID,
    )
    .execute(&pool)
    .await?;
    sqlx::query!("INSERT INTO document_sub_type (document_id, sub_type) VALUES ('document-one', 'task'), ('document-trashed', 'task')")
        .execute(&pool)
        .await?;
    for document_id in ["document-one", "document-trashed"] {
        sqlx::query!(
            "INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values) VALUES (gen_random_uuid(), $1, 'TASK', $2, jsonb_build_object('type', 'SelectOption', 'value', jsonb_build_array($3::text)))",
            document_id,
            SystemPropertyKey::STATUS_UUID,
            option_id.to_string(),
        )
        .execute(&pool)
        .await?;
    }
    sqlx::query!("INSERT INTO \"DocumentInstance\" (id, \"revisionName\", \"documentId\", \"createdAt\", \"updatedAt\", sha) VALUES (999, 'trashed', 'document-trashed', now(), now(), 'sha')")
        .execute(&pool)
        .await?;
    sqlx::query!(
        "INSERT INTO \"UserHistory\" (\"userId\", \"itemId\", \"itemType\", \"createdAt\", \"updatedAt\") VALUES ($1, 'document-one', 'document', now(), now())",
        owner,
    )
    .execute(&pool)
    .await?;

    let preview = batch_get_document_preview_v2(
        &pool,
        &["document-one".into(), "document-trashed".into()],
        Some(&viewer),
    )
    .await?;
    for result in preview {
        assert!(
            matches!(result, DocumentPreviewV2::Found(data) if matches!(data.sub_type, Some(DocumentPreviewDataSubType::Task { is_completed: true })))
        );
    }
    let history = crate::history::get_user_history(&pool, &owner).await?;
    assert!(history.iter().any(|item| matches!(item, Item::Document(doc) if matches!(doc.sub_type, Some(BasicDocumentSubType::Task { is_completed: true })))));
    let pins = crate::pins::get_pins(pool.clone(), &owner).await?;
    assert!(pins.iter().any(|pin| matches!(&pin.item, Item::Document(doc) if matches!(doc.sub_type, Some(BasicDocumentSubType::Task { is_completed: true })))));
    let trash = crate::recents::deleted::get_recently_deleted(&pool, &owner, None, 10).await?;
    assert!(trash.items.iter().any(|item| matches!(item, Item::Document(doc) if matches!(doc.sub_type, Some(BasicDocumentSubType::Task { is_completed: true })))));

    sqlx::query!(
        "UPDATE property_definitions SET is_status = true WHERE id = $1",
        SystemPropertyKey::PRIORITY_UUID,
    )
    .execute(&pool)
    .await?;
    let foreign_option_id = Uuid::from_u128(0x100);
    sqlx::query!(
        "INSERT INTO property_options (id, property_definition_id, string_value, status_category) VALUES ($1, $2, 'Finished elsewhere', 'completed')",
        foreign_option_id,
        SystemPropertyKey::PRIORITY_UUID,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE entity_properties SET values = jsonb_build_object('type', 'SelectOption', 'value', jsonb_build_array($1::text)) WHERE entity_id = ANY($2) AND property_definition_id = $3",
        foreign_option_id.to_string(),
        &["document-one".to_string(), "document-trashed".to_string()],
        SystemPropertyKey::STATUS_UUID,
    )
    .execute(&pool)
    .await?;
    let preview = batch_get_document_preview_v2(
        &pool,
        &["document-one".into(), "document-trashed".into()],
        Some(&viewer),
    )
    .await?;
    for result in preview {
        assert!(
            matches!(result, DocumentPreviewV2::Found(data) if matches!(data.sub_type, Some(DocumentPreviewDataSubType::Task { is_completed: false })))
        );
    }
    let history = crate::history::get_user_history(&pool, &owner).await?;
    assert!(history.iter().any(|item| matches!(item, Item::Document(doc) if matches!(doc.sub_type, Some(BasicDocumentSubType::Task { is_completed: false })))));
    let pins = crate::pins::get_pins(pool.clone(), &owner).await?;
    assert!(pins.iter().any(|pin| matches!(&pin.item, Item::Document(doc) if matches!(doc.sub_type, Some(BasicDocumentSubType::Task { is_completed: false })))));
    let trash = crate::recents::deleted::get_recently_deleted(&pool, &owner, None, 10).await?;
    assert!(trash.items.iter().any(|item| matches!(item, Item::Document(doc) if matches!(doc.sub_type, Some(BasicDocumentSubType::Task { is_completed: false })))));
    Ok(())
}

#[sqlx::test]
async fn status_option_decoder_rejects_unknown_values(pool: Pool<Postgres>) -> anyhow::Result<()> {
    for value in [
        serde_json::json!({"type": "SelectOption", "value": "not-an-array"}),
        serde_json::json!({"type": "SelectOption", "value": {}}),
        serde_json::json!({"type": "SelectOption", "value": null}),
        serde_json::json!({"type": "SelectOption"}),
        serde_json::json!({"type": "Text", "value": ["00000001-0000-0000-0002-000000000004"]}),
        serde_json::json!({"type": "SelectOption", "value": ["not-a-uuid"]}),
        serde_json::json!({"type": "SelectOption", "value": ["00000001-0000-0000-0002-000000000004", "00000001-0000-0000-0002-000000000001"]}),
        serde_json::json!({"type": "SelectOption", "value": [42]}),
        serde_json::json!({"type": "SelectOption", "value": []}),
    ] {
        let decoded: Option<uuid::Uuid> =
            sqlx::query_scalar!("SELECT status_option_id($1::jsonb)", value)
                .fetch_one(&pool)
                .await?;
        assert_eq!(decoded, None);
    }
    let decoded: Option<uuid::Uuid> =
        sqlx::query_scalar!(
            "SELECT status_option_id($1::jsonb)",
            serde_json::json!({"type": "SelectOption", "value": ["00000001-0000-0000-0002-000000000004"]})
        )
            .fetch_one(&pool)
            .await?;
    assert_eq!(
        decoded,
        Some(uuid::Uuid::parse_str(
            "00000001-0000-0000-0002-000000000004"
        )?)
    );
    Ok(())
}
