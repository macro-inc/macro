use chrono::TimeZone;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;
use crate::domain::models::PropDeclaration;

const DOCUMENT: &str = "0190f5a0-0000-7000-8000-000000000001";

async fn artifact_document(pool: &PgPool) {
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner, "fileType") VALUES ($1, 'Pipeline', 'macro|ava@example.com', 'artifact')"#,
        DOCUMENT,
    )
    .execute(pool)
    .await
    .unwrap();
}

fn version(number: VersionNumber, files: &[(&str, &str, u64)]) -> ArtifactVersion {
    let mut declares = Declares::default();
    declares.props.insert(
        "project".to_owned(),
        PropDeclaration::Entity {
            entity_type: "project".to_owned(),
        },
    );
    ArtifactVersion {
        document_id: DOCUMENT.to_owned(),
        number,
        files: files
            .iter()
            .map(|(path, sha256, size)| {
                (
                    (*path).to_owned(),
                    StoredFile {
                        sha256: (*sha256).to_owned(),
                        size: *size,
                        content_type: "text/html; charset=utf-8".to_owned(),
                    },
                )
            })
            .collect(),
        scenes: vec![Scene {
            id: "main".to_owned(),
            title: "Main".to_owned(),
            path: "index.html".to_owned(),
        }],
        runtime: RuntimeVersion::V1,
        declares,
        message: Some(format!("save {number}")),
        publisher: Publisher {
            user_id: MacroUserIdStr::try_from("macro|ava@example.com".to_owned()).unwrap(),
            bot_id: Some(BotId::TEST_A),
        },
        created_at: Utc.with_ymd_and_hms(2026, 11, 30, 12, 0, 0).unwrap(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn versions_are_saved_densely_and_read_back_whole(pool: PgPool) {
    artifact_document(&pool).await;
    let versions = PgArtifactVersions::new(pool);
    assert_eq!(versions.current_number(DOCUMENT).await.unwrap(), None);

    let first = version(1, &[("index.html", &"a".repeat(64), 10)]);
    assert!(versions.insert_next(&first).await.unwrap());
    assert_eq!(versions.version(DOCUMENT, 1).await.unwrap(), Some(first));

    // Skipping a number or saving one twice stores nothing.
    assert!(!versions.insert_next(&version(3, &[])).await.unwrap());
    assert!(!versions.insert_next(&version(1, &[])).await.unwrap());

    let second = version(
        2,
        &[
            ("index.html", &"b".repeat(64), 20),
            ("a.js", &"a".repeat(64), 10),
        ],
    );
    assert!(versions.insert_next(&second).await.unwrap());
    assert_eq!(versions.current_number(DOCUMENT).await.unwrap(), Some(2));

    let summaries = versions.summaries(DOCUMENT).await.unwrap();
    let shape: Vec<_> = summaries
        .iter()
        .map(|summary| (summary.number, summary.file_count, summary.total_size))
        .collect();
    assert_eq!(shape, vec![(2, 2, 30), (1, 1, 10)]);
    assert_eq!(summaries[0].publisher.bot_id, Some(BotId::TEST_A));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stored_content_is_found_only_on_its_artifact(pool: PgPool) {
    artifact_document(&pool).await;
    let versions = PgArtifactVersions::new(pool);
    versions
        .insert_next(&version(1, &[("index.html", &"a".repeat(64), 10)]))
        .await
        .unwrap();

    let found = versions
        .references(DOCUMENT, &"a".repeat(64))
        .await
        .unwrap();
    assert_eq!(found.map(|file| file.size), Some(10));
    assert_eq!(
        versions
            .references(DOCUMENT, &"b".repeat(64))
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        versions
            .references("0190f5a0-0000-7000-8000-000000000002", &"a".repeat(64))
            .await
            .unwrap(),
        None
    );
}
