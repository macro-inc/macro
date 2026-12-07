use crate::pg_soup_repo::unexpanded::{
    by_cursor::unexpanded_generic_cursor_soup, by_ids::unexpanded_soup_by_ids,
};
use entity_kind::EntityType;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use pagination_types::Identify;
use pagination_types::{PaginateOn, Query, SimpleSortMethod};
use soup_types::item::SoupItem;
use sqlx::{Pool, Postgres};
use std::collections::HashMap;
use uuid::Uuid;

// testing the sorting methods work as expected
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("simple_items")
    )
)]
async fn test_unexpanded_generic_sorting_methods(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let user_id = MacroUserIdStr::parse_from_str("macro|user@user.com").unwrap();

    let get_item_ids =
        |items: &[SoupItem]| -> Vec<Uuid> { items.iter().map(|item| item.id()).collect() };

    {
        let result = unexpanded_generic_cursor_soup(
            &pool,
            user_id.copied(),
            10,
            Query::Sort(SimpleSortMethod::ViewedAt, ()),
        )
        .await?;
        assert_eq!(result.len(), 3, "LastViewed should return 3 items");

        let item_ids = get_item_ids(&result);
        let expected_ids = vec![
            Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa").unwrap(),
            Uuid::parse_str("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb").unwrap(),
            Uuid::parse_str("cccccccc-cccc-cccc-cccc-cccccccccccc").unwrap(),
        ];
        assert_eq!(
            item_ids, expected_ids,
            "Failed to sort correctly by LastViewed"
        );
    }

    {
        let result = unexpanded_generic_cursor_soup(
            &pool,
            user_id.copied(),
            10,
            Query::Sort(SimpleSortMethod::UpdatedAt, ()),
        )
        .await?;
        assert_eq!(result.len(), 3, "UpdatedAt should return 3 items");

        let item_ids = get_item_ids(&result);
        let expected_ids = vec![
            Uuid::parse_str("cccccccc-cccc-cccc-cccc-cccccccccccc").unwrap(),
            Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa").unwrap(),
            Uuid::parse_str("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb").unwrap(),
        ];
        assert_eq!(
            item_ids, expected_ids,
            "Failed to sort correctly by UpdatedAt"
        );
    }

    {
        let result = unexpanded_generic_cursor_soup(
            &pool,
            user_id,
            10,
            Query::Sort(SimpleSortMethod::CreatedAt, ()),
        )
        .await?;
        assert_eq!(result.len(), 3, "CreatedAt should return 3 items");

        let item_ids = get_item_ids(&result);
        let expected_ids = vec![
            Uuid::parse_str("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb").unwrap(),
            Uuid::parse_str("cccccccc-cccc-cccc-cccc-cccccccccccc").unwrap(),
            Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa").unwrap(),
        ];
        assert_eq!(
            item_ids, expected_ids,
            "Failed to sort correctly by CreatedAt"
        );
    }

    Ok(())
}

// testing the sorting with mixed item types works as expected
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("mixed_items_unexpanded")
    )
)]
async fn test_unexpanded_generic_mixed_types_sorting(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let user_id = MacroUserIdStr::parse_from_str("macro|user@user.com").unwrap();

    // --- Helper to extract IDs for easy comparison ---
    let get_item_ids =
        |items: &[SoupItem]| -> Vec<Uuid> { items.iter().map(|item| item.id()).collect() };

    // --- Case 1: Test SortMethod::LastViewed ---
    {
        let result = unexpanded_generic_cursor_soup(
            &pool,
            user_id.copied(),
            10,
            Query::Sort(SimpleSortMethod::ViewedAt, ()),
        )
        .await?;
        assert_eq!(result.len(), 3, "LastViewed should return 3 items");

        let item_ids = get_item_ids(&result);
        let expected_ids = vec![
            Uuid::parse_str("dddddddd-dddd-dddd-dddd-dddddddddddd").unwrap(),
            Uuid::parse_str("ffffffff-ffff-ffff-ffff-ffffffffffff").unwrap(),
            Uuid::parse_str("cccccccc-1111-1111-1111-111111111111").unwrap(),
        ];
        assert_eq!(
            item_ids, expected_ids,
            "Failed to sort correctly by LastViewed"
        );

        // Perform detailed property checks once, since the set of items is the same.
        let items_map: std::collections::HashMap<Uuid, &SoupItem> = result
            .iter()
            .map(|item| {
                let id = item.id();
                (id, item)
            })
            .collect();

        let test_doc_uuid = Uuid::parse_str("dddddddd-dddd-dddd-dddd-dddddddddddd").unwrap(); // test-document
        let test_chat_uuid = Uuid::parse_str("cccccccc-1111-1111-1111-111111111111").unwrap(); // test-chat
        let test_project_uuid = Uuid::parse_str("ffffffff-ffff-ffff-ffff-ffffffffffff").unwrap(); // test-project

        if let Some(SoupItem::Document(doc)) = items_map.get(&test_doc_uuid) {
            assert_eq!(doc.name, "Document Charlie");
            assert_eq!(doc.file_type.as_deref(), Some("pdf"));
        } else {
            panic!("Missing test-document");
        }
        if let Some(SoupItem::Chat(chat)) = items_map.get(&test_chat_uuid) {
            assert_eq!(chat.name, "Chat Bravo");
            assert_eq!(chat.model.as_deref(), Some("gpt-4o"));
        } else {
            panic!("Missing test-chat");
        }
        if let Some(SoupItem::Project(project)) = items_map.get(&test_project_uuid) {
            assert_eq!(project.name, "Project Alpha");
        } else {
            panic!("Missing test-project");
        }
    }

    // --- Case 2: Test SortMethod::UpdatedAt ---
    {
        let result = unexpanded_generic_cursor_soup(
            &pool,
            user_id.copied(),
            10,
            Query::Sort(SimpleSortMethod::UpdatedAt, ()),
        )
        .await?;
        assert_eq!(result.len(), 3, "UpdatedAt should return 3 items");

        let item_ids = get_item_ids(&result);
        let expected_ids = vec![
            Uuid::parse_str("cccccccc-1111-1111-1111-111111111111").unwrap(),
            Uuid::parse_str("dddddddd-dddd-dddd-dddd-dddddddddddd").unwrap(),
            Uuid::parse_str("ffffffff-ffff-ffff-ffff-ffffffffffff").unwrap(),
        ];
        assert_eq!(
            item_ids, expected_ids,
            "Failed to sort correctly by UpdatedAt"
        );
    }

    // --- Case 3: Test SortMethod::CreatedAt ---
    {
        let result = unexpanded_generic_cursor_soup(
            &pool,
            user_id,
            10,
            Query::Sort(SimpleSortMethod::CreatedAt, ()),
        )
        .await?;
        assert_eq!(result.len(), 3, "CreatedAt should return 3 items");

        let item_ids = get_item_ids(&result);
        let expected_ids = vec![
            Uuid::parse_str("ffffffff-ffff-ffff-ffff-ffffffffffff").unwrap(),
            Uuid::parse_str("cccccccc-1111-1111-1111-111111111111").unwrap(),
            Uuid::parse_str("dddddddd-dddd-dddd-dddd-dddddddddddd").unwrap(),
        ];
        assert_eq!(
            item_ids, expected_ids,
            "Failed to sort correctly by CreatedAt"
        );
    }

    Ok(())
}

// testing the cursor based pagination works as expected
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("mixed_items_unexpanded_history")
    )
)]
async fn test_get_user_items_unexpanded_cursor(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let user_id = MacroUserIdStr::parse_from_str("macro|user@user.com").unwrap();
    let result = unexpanded_generic_cursor_soup(
        &pool,
        user_id.copied(),
        1,
        Query::Sort(SimpleSortMethod::ViewedAt, ()),
    )
    .await?
    .into_iter()
    .paginate_on(1, SimpleSortMethod::ViewedAt)
    .into_page();

    assert_eq!(result.items.len(), 1, "Should get 1 item");

    let expected_doc_uuid = Uuid::parse_str("dddddddd-dddd-dddd-dddd-dddddddddddd").unwrap();
    match &result.items[0] {
        SoupItem::Document(doc) => {
            assert_eq!(
                doc.id, expected_doc_uuid,
                "First item should be document with ID test-document"
            );
        }
        _ => panic!("First item should be a document"),
    }

    let items_page2 = unexpanded_generic_cursor_soup(
        &pool,
        user_id,
        1,
        Query::new(
            result.next_cursor.map(|s| {
                let decoded = s.decode_json().unwrap();
                pagination_types::Cursor {
                    id: decoded.id,
                    limit: decoded.limit,
                    val: decoded.val,
                    filter: decoded.filter,
                }
            }),
            SimpleSortMethod::ViewedAt,
            (),
        ),
    )
    .await?;

    assert_eq!(items_page2.len(), 1, "Should get 1 item");

    let expected_proj_uuid = Uuid::parse_str("ffffffff-ffff-ffff-ffff-ffffffffffff").unwrap();
    match &items_page2[0] {
        SoupItem::Project(project) => {
            assert_eq!(
                project.id, expected_proj_uuid,
                "Second item should be project with ID test-project"
            );
        }
        _ => panic!("Second item should be a project"),
    }

    Ok(())
}

// Test that unexpanded_soup_by_ids only includes explicit access
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("mixed_items_unexpanded")
    )
)]
async fn test_unexpanded_soup_by_ids(pool: Pool<Postgres>) {
    let user_id = MacroUserIdStr::parse_from_str("macro|user@user.com").unwrap();

    // Request specific items in a specific order
    let entities = [
        EntityType::Chat.with_entity_str("cccccccc-1111-1111-1111-111111111111"),
        EntityType::Document.with_entity_str("dddddddd-dddd-dddd-dddd-dddddddddddd"),
        EntityType::Project.with_entity_str("ffffffff-ffff-ffff-ffff-ffffffffffff"),
        EntityType::Document.with_entity_str("00000000-0000-0000-0000-000000000000"), // Should not appear in results
    ];

    let items = unexpanded_soup_by_ids(&pool, user_id, &entities)
        .await
        .unwrap();

    // Should get 3 items (the non-existent one is excluded)
    assert_eq!(
        items.len(),
        3,
        "Should get 3 items (excluding non-existent)"
    );

    // all 3 types should exist
    items
        .iter()
        .find(|x| matches!(x, SoupItem::Document(_)))
        .unwrap();
    let chat = items
        .iter()
        .find_map(|item| match item {
            SoupItem::Chat(chat) => Some(chat),
            _ => None,
        })
        .unwrap();
    assert_eq!(chat.model.as_deref(), Some("gpt-4o"));
    items
        .iter()
        .find(|x| matches!(x, SoupItem::Project(_)))
        .unwrap();
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("mixed_items_unexpanded")
    )
)]
async fn it_should_be_empty(pool: Pool<Postgres>) {
    let user_id = MacroUserIdStr::parse_from_str("macro|user@user.com").unwrap();
    // Test with empty entity list
    let empty_result = unexpanded_soup_by_ids(&pool, user_id.copied(), [])
        .await
        .unwrap();
    assert_eq!(empty_result.len(), 0, "Should return empty for empty input");

    // Test with only non-existent items
    let non_existent_entities = [
        EntityType::Document.with_entity_str("00000000-0000-0000-0000-000000000001"),
        EntityType::Chat.with_entity_str("00000000-0000-0000-0000-000000000002"),
        EntityType::Project.with_entity_str("00000000-0000-0000-0000-000000000003"),
    ];

    let empty_result = unexpanded_soup_by_ids(&pool, user_id, &non_existent_entities)
        .await
        .unwrap();
    assert_eq!(
        empty_result.len(),
        0,
        "Should return empty for non-existent items"
    );
}

// Test that unexpanded_soup_by_ids correctly handles mixed entity types
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("simple_items")
    )
)]
async fn test_unexpanded_soup_by_ids_simple(pool: Pool<Postgres>) {
    let user_id = MacroUserIdStr::parse_from_str("macro|user@user.com").unwrap();

    // Request documents in a specific order
    let entities = [
        EntityType::Document.with_entity_str("cccccccc-cccc-cccc-cccc-cccccccccccc"),
        EntityType::Document.with_entity_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"),
        EntityType::Document.with_entity_str("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"),
    ];

    let items = unexpanded_soup_by_ids(&pool, user_id.copied(), &entities)
        .await
        .unwrap();

    assert_eq!(items.len(), 3, "Should get all 3 documents");

    // Test with duplicate entity IDs (should still return unique items)
    let entities_with_duplicates = [
        EntityType::Document.with_entity_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"),
        EntityType::Document.with_entity_str("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"),
        EntityType::Document.with_entity_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"), // Duplicate
        EntityType::Document.with_entity_str("cccccccc-cccc-cccc-cccc-cccccccccccc"),
    ];

    let items = unexpanded_soup_by_ids(&pool, user_id.copied(), &entities_with_duplicates)
        .await
        .unwrap();

    assert_eq!(
        items.len(),
        3,
        "Should get 3 unique documents despite duplicates"
    );
}

// Test that unexpanded_soup_by_ids respects access control
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("mixed_items_unexpanded_history")
    )
)]
async fn test_unexpanded_soup_by_ids_access_control(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let user_id = MacroUserIdStr::parse_from_str("macro|user@user.com").unwrap();

    // Request all items, but only those with explicit access should be returned
    let entities = [
        EntityType::Document.with_entity_str("dddddddd-dddd-dddd-dddd-dddddddddddd"),
        EntityType::Chat.with_entity_str("cccccccc-1111-1111-1111-111111111111"),
        EntityType::Project.with_entity_str("ffffffff-ffff-ffff-ffff-ffffffffffff"),
    ];

    let items = unexpanded_soup_by_ids(&pool, user_id, &entities).await?;

    // User should have access to all three items based on the fixture
    assert_eq!(items.len(), 3, "Should have access to all three items");

    // Test with a different user who might not have access
    let other_user_id = MacroUserIdStr::parse_from_str("macro|other@user.com").unwrap();
    let other_items = unexpanded_soup_by_ids(&pool, other_user_id, &entities).await?;

    // Other user shouldn't have access to any items (based on typical fixture setup)
    assert_eq!(
        other_items.len(),
        0,
        "Other user should not have access to any items"
    );

    Ok(())
}

// Test that is_completed field is correctly set based on task status
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("tasks_with_is_completed")
    )
)]
async fn test_is_completed_field(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let user_id = MacroUserIdStr::parse_from_str("macro|user@user.com").unwrap();
    let custom_completed = Uuid::new_v4();
    sqlx::query!(
        "INSERT INTO property_options (id, property_definition_id, string_value, status_category) VALUES ($1, $2, $3, $4)",
        custom_completed,
        system_properties_core::model::SystemPropertyKey::STATUS_UUID,
        "Custom finished",
        "completed"
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE entity_properties SET values = jsonb_build_object('type', 'SelectOption', 'value', jsonb_build_array($1::text)) WHERE entity_id = $2 AND entity_type = 'TASK' AND property_definition_id = $3",
        custom_completed.to_string(),
        "11111111-1111-1111-1111-111111111111",
        system_properties_core::model::SystemPropertyKey::STATUS_UUID
    )
    .execute(&pool)
    .await?;

    sqlx::query!(
        "UPDATE property_options SET status_category = 'started' WHERE id = $1",
        system_properties_core::model::StatusOption::COMPLETED_UUID,
    )
    .execute(&pool)
    .await?;
    let result = unexpanded_generic_cursor_soup(
        &pool,
        user_id.copied(),
        10,
        Query::Sort(SimpleSortMethod::UpdatedAt, ()),
    )
    .await?;

    assert_eq!(result.len(), 4, "Should return 4 documents");

    // Create a map of document IDs to their is_completed values
    let mut is_completed_map: HashMap<Uuid, Option<bool>> = HashMap::new();

    for item in &result {
        if let SoupItem::Document(doc) = item {
            is_completed_map.insert(
                doc.id,
                doc.sub_type.as_ref().and_then(|st| st.is_task_completed()),
            );
        }
    }

    // Verify is_completed values
    let completed_task_id = Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap();
    let incomplete_task_id = Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap();
    let task_no_status_id = Uuid::parse_str("33333333-3333-3333-3333-333333333333").unwrap();
    let regular_doc_id = Uuid::parse_str("44444444-4444-4444-4444-444444444444").unwrap();

    assert_eq!(
        is_completed_map.get(&completed_task_id),
        Some(&Some(true)),
        "Completed task should have is_completed = true"
    );

    let ids = [EntityType::Document.with_entity_str("11111111-1111-1111-1111-111111111111")];
    let by_id = unexpanded_soup_by_ids(&pool, user_id.copied(), &ids).await?;
    assert!(matches!(
        by_id.as_slice(),
        [SoupItem::Document(doc)] if doc.sub_type.as_ref().is_some_and(|sub_type| sub_type.is_task_completed() == Some(true))
    ));

    assert_eq!(
        is_completed_map.get(&incomplete_task_id),
        Some(&Some(false)),
        "Incomplete task should have is_completed = false"
    );

    assert_eq!(
        is_completed_map.get(&task_no_status_id),
        Some(&Some(false)),
        "Task without status should have is_completed = false"
    );

    assert_eq!(
        is_completed_map.get(&regular_doc_id),
        Some(&None),
        "Regular document should have is_completed = None"
    );

    Ok(())
}
