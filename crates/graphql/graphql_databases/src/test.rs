use std::sync::{Arc, Mutex};

use async_graphql::{Context, EmptyMutation, EmptySubscription, Object, Schema, value};
use chrono::TimeZone;
use databases_core::models::{
    DatabaseRowSearchHit, DatabaseRowSearchRequest, MAX_ROW_SEARCH_LIMIT, RowId, TableId, Viewer,
};
use databases_core::ports::DatabaseRowSearchService;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};

use super::*;

#[test]
fn repository_failures_are_internal_and_do_not_expose_details() {
    let error =
        graphql_error(DatabaseError::Repo(rootcause::report!("private connection details")).into());
    assert_eq!(error.message, "The database view could not be read.");
    assert_eq!(
        error.extensions.unwrap().get("code"),
        Some(&async_graphql::Value::from("INTERNAL_SERVER_ERROR"))
    );
    let missing = graphql_error(DatabaseError::NotFound.into());
    assert_eq!(missing.message, "not found");
    assert_eq!(
        missing.extensions.unwrap().get("code"),
        Some(&async_graphql::Value::from("NOT_FOUND"))
    );
}

struct FakeRowSearch {
    recorded: Mutex<Vec<(String, DatabaseRowSearchRequest)>>,
    hits: Vec<DatabaseRowSearchHit>,
}

impl DatabaseRowSearchService for FakeRowSearch {
    async fn search_rows(
        &self,
        viewer: &Viewer,
        request: DatabaseRowSearchRequest,
    ) -> Result<Vec<DatabaseRowSearchHit>, DatabaseError> {
        self.recorded
            .lock()
            .unwrap()
            .push((viewer.user_id.to_string(), request));
        Ok(self.hits.clone())
    }
}

struct TestQuery;

#[Object]
impl TestQuery {
    async fn search_database_rows(
        &self,
        ctx: &Context<'_>,
        query: String,
        limit: Option<i32>,
    ) -> async_graphql::Result<Vec<GraphqlDatabaseRowSearchHit>> {
        resolve_search_database_rows(ctx, query, limit).await
    }
}

#[tokio::test]
async fn search_database_rows_forwards_viewer_clamps_limit_and_serializes_hits() {
    let row_id = RowId::generate();
    let table_id = TableId::generate();
    let database_id = DatabaseId::generate();
    let updated_at = chrono::Utc.with_ymd_and_hms(2026, 12, 9, 18, 0, 0).unwrap();

    let fake = Arc::new(FakeRowSearch {
        recorded: Mutex::new(Vec::new()),
        hits: vec![DatabaseRowSearchHit {
            row_id,
            table_id,
            database_id,
            title: Some("Launch checklist".into()),
            table_name: "Tasks".into(),
            database_name: "Ops".into(),
            database_appearance: Some(entity_kind::EntityAppearance {
                icon: Some(entity_kind::AppearanceIcon::Emoji {
                    value: "🚀".into()
                }),
                color: Some(entity_kind::AppearanceColor::Blue),
            }),
            updated_at,
        }],
    });
    let user = MacroUserIdStr::parse_from_str("macro|viewer@example.com")
        .unwrap()
        .into_owned();
    let schema = Schema::build(TestQuery, EmptyMutation, EmptySubscription)
        .data(user)
        .data(DatabaseRowSearchGraphqlContext::new(fake.clone()))
        .finish();

    let response = schema
        .execute(
            r#"{
                searchDatabaseRows(query: "  launch  ", limit: 999) {
                    id
                    tableId
                    databaseId
                    title
                    tableName
                    databaseName
                    databaseAppearance
                    updatedAt
                }
            }"#,
        )
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data,
        value!({
            "searchDatabaseRows": [{
                "id": row_id.to_string(),
                "tableId": table_id.to_string(),
                "databaseId": database_id.to_string(),
                "title": "Launch checklist",
                "tableName": "Tasks",
                "databaseName": "Ops",
                "databaseAppearance": {
                    "icon": { "kind": "emoji", "value": "🚀" },
                    "color": "blue"
                },
                "updatedAt": updated_at.to_rfc3339(),
            }]
        })
    );
    assert_eq!(
        *fake.recorded.lock().unwrap(),
        vec![(
            "macro|viewer@example.com".into(),
            DatabaseRowSearchRequest {
                query: "launch".into(),
                limit: MAX_ROW_SEARCH_LIMIT,
            }
        )]
    );
}
