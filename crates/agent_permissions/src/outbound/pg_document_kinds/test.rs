use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_uuid::Uuid;
use sqlx::PgPool;

use super::*;

const OWNER: &str = "macro|kinds@example.com";

async fn owner(pool: &PgPool) {
    let macro_user_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
        macro_user_id,
        OWNER,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
        OWNER,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn document(pool: &PgPool, id: &str, file_type: &str) {
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner, "fileType") VALUES ($1, $1, $2, $3)"#,
        id,
        OWNER,
        file_type,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reads_each_documents_real_class(pool: PgPool) {
    owner(&pool).await;
    document(&pool, "doc", "md").await;
    document(&pool, "task", "md").await;
    document(&pool, "sheet", "spreadsheet").await;
    sqlx::query!("INSERT INTO document_sub_type (document_id, sub_type) VALUES ('task', 'task')")
        .execute(&pool)
        .await
        .unwrap();
    let kinds = PgDocumentKinds::new(pool);
    assert_eq!(
        kinds.class_of("doc").await.unwrap(),
        Some(DocumentClass::Document)
    );
    assert_eq!(
        kinds.class_of("task").await.unwrap(),
        Some(DocumentClass::Task)
    );
    assert_eq!(
        kinds.class_of("sheet").await.unwrap(),
        Some(DocumentClass::Spreadsheet)
    );
    assert_eq!(kinds.class_of("missing").await.unwrap(), None);
}
