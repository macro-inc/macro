use shared_types::document::BomPart;
use sqlx::{Pool, Postgres};

use super::*;

fn ids(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("docx_files"))
)]
async fn a_read_by_id_returns_only_the_named_live_uploaded_docx_files(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let documents = get_docx_files_by_ids(
        &pool,
        &ids(&[
            "docx-b",
            "docx-a",
            "docx-trashed",
            "docx-not-uploaded",
            "pdf-named",
            "docx-no-bom",
            "missing",
        ]),
    )
    .await?;

    let found: Vec<&str> = documents
        .iter()
        .map(|document| document.document_id.as_str())
        .collect();
    assert_eq!(found, ["docx-a", "docx-b"]);

    let docx_a = &documents[0];
    assert_eq!(
        docx_a.document_version_id, 2,
        "the latest bill of materials"
    );
    let parts: Vec<BomPart> = serde_json::from_value(
        docx_a
            .document_bom
            .clone()
            .expect("docx-a has stored parts"),
    )?;
    let mut shas: Vec<&str> = parts.iter().map(|part| part.sha.as_str()).collect();
    shas.sort_unstable();
    assert_eq!(shas, ["sha-a-document", "sha-a-styles"]);
    Ok(())
}

#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("docx_files"))
)]
async fn a_read_by_id_refuses_more_ids_than_the_limit(pool: Pool<Postgres>) {
    let too_many: Vec<String> = (0..=MAX_DOCUMENT_IDS).map(|i| format!("doc-{i}")).collect();

    assert!(get_docx_files_by_ids(&pool, &too_many).await.is_err());
}
