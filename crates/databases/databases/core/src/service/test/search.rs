//! Domain service tests for cross-database row search: authorization boundary,
//! query normalization, and limit clamping.

use super::*;
use crate::models::{
    DEFAULT_ROW_SEARCH_LIMIT, DatabaseRowSearchHit, DatabaseRowSearchRequest, MAX_ROW_SEARCH_LIMIT,
};
use crate::ports::DatabaseRowSearchService;

fn hit_in(database_id: DatabaseId, title: Option<&str>) -> DatabaseRowSearchHit {
    DatabaseRowSearchHit {
        row_id: RowId::generate(),
        table_id: TableId::generate(),
        database_id,
        title: title.map(Into::into),
        table_name: "Tasks".into(),
        database_name: "Tracker".into(),
        database_appearance: None,
        updated_at: Utc::now(),
    }
}

#[tokio::test]
async fn viewer_only_searches_authorized_databases_and_stranger_skips_repo() {
    let world: Shared = Arc::default();
    let hidden = DatabaseId::generate();
    let shared = DatabaseId::generate();
    let shared_hit = hit_in(shared, Some("Ship search"));
    {
        let mut world = world.lock().unwrap();
        world.search_hits = vec![hit_in(hidden, Some("Secret row")), shared_hit.clone()];
        world
            .grants
            .insert(VIEWER.into(), vec![(shared, AccessLevel::View)]);
    }

    let listed = service(&world)
        .search_rows(
            &viewer(VIEWER),
            DatabaseRowSearchRequest::new("  ship  ", Some(10)),
        )
        .await
        .unwrap();
    assert_eq!(listed, vec![shared_hit]);
    assert_eq!(
        world.lock().unwrap().search_calls,
        vec![(vec![shared], "ship".into(), 10)]
    );

    let stranger = service(&world)
        .search_rows(
            &viewer(STRANGER),
            DatabaseRowSearchRequest::new("secret", None),
        )
        .await
        .unwrap();
    assert_eq!(stranger, vec![]);
    // Stranger has no accessible databases, so the repository is never queried.
    assert_eq!(world.lock().unwrap().search_calls.len(), 1);
}

#[tokio::test]
async fn request_and_service_clamp_limit_and_trim_query() {
    let default_req = DatabaseRowSearchRequest::new("  hello  ", None);
    assert_eq!(default_req.query, "hello");
    assert_eq!(default_req.limit, DEFAULT_ROW_SEARCH_LIMIT);

    let zero_req = DatabaseRowSearchRequest::new("", Some(0));
    assert_eq!(zero_req.limit, 1);

    let huge_req = DatabaseRowSearchRequest::new("x", Some(999));
    assert_eq!(huge_req.limit, MAX_ROW_SEARCH_LIMIT);

    // Even a manually constructed out-of-bounds request is clamped by the service.
    let world: Shared = Arc::default();
    let shared = DatabaseId::generate();
    world
        .lock()
        .unwrap()
        .grants
        .insert(VIEWER.into(), vec![(shared, AccessLevel::Edit)]);

    service(&world)
        .search_rows(
            &viewer(VIEWER),
            DatabaseRowSearchRequest {
                query: "  raw  ".into(),
                limit: 0,
            },
        )
        .await
        .unwrap();
    service(&world)
        .search_rows(
            &viewer(VIEWER),
            DatabaseRowSearchRequest {
                query: "raw".into(),
                limit: 500,
            },
        )
        .await
        .unwrap();

    assert_eq!(
        world.lock().unwrap().search_calls,
        vec![
            (vec![shared], "raw".into(), 1),
            (vec![shared], "raw".into(), MAX_ROW_SEARCH_LIMIT),
        ]
    );
}
