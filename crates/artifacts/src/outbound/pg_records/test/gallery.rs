//! Remix origins and gallery listings.

use crate::domain::gallery::models::GalleryListing;
use crate::domain::gallery::ports::GalleryListings;

use super::*;

const THIRD_DOCUMENT: &str = "0190f5a0-0000-7000-8000-000000000003";

async fn version(pool: &PgPool, document_id: &str, number: i32, saved_at: &str) {
    sqlx::query!(
        r#"
        INSERT INTO artifact_versions
            (document_id, number, files, scenes, runtime, declares, user_id, created_at)
        VALUES ($1, $2, '{}', '[]', '2', '{}', $3, $4::text::timestamptz)
        "#,
        document_id,
        number,
        OWNER,
        saved_at,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_remix_records_where_it_came_from_after_the_original_is_deleted(pool: PgPool) {
    let records = PgArtifactRecords::new(pool.clone());
    artifact_document(&pool, DOCUMENT).await;
    artifact_document(&pool, OTHER_DOCUMENT).await;
    records.insert(DOCUMENT, None).await.unwrap();
    let origin = RemixOrigin {
        document_id: Some(DOCUMENT.to_owned()),
        version: 3,
    };
    records.insert(OTHER_DOCUMENT, Some(&origin)).await.unwrap();

    assert_eq!(records.remix_origin(DOCUMENT).await.unwrap(), None);
    assert_eq!(
        records.remix_origin(OTHER_DOCUMENT).await.unwrap(),
        Some(origin)
    );

    sqlx::query!(r#"DELETE FROM "Document" WHERE id = $1"#, DOCUMENT)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        records.remix_origin(OTHER_DOCUMENT).await.unwrap(),
        Some(RemixOrigin {
            document_id: None,
            version: 3,
        })
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_gallery_lists_the_teams_listed_artifacts_newest_first(pool: PgPool) {
    let records = PgArtifactRecords::new(pool.clone());
    owner_in_team(&pool).await;
    for document_id in [DOCUMENT, OTHER_DOCUMENT, THIRD_DOCUMENT] {
        artifact_document(&pool, document_id).await;
    }
    records.insert(DOCUMENT, None).await.unwrap();
    records
        .insert(
            OTHER_DOCUMENT,
            Some(&RemixOrigin {
                document_id: Some(DOCUMENT.to_owned()),
                version: 1,
            }),
        )
        .await
        .unwrap();
    records.insert(THIRD_DOCUMENT, None).await.unwrap();
    version(&pool, DOCUMENT, 1, "2026-11-01T00:00:00Z").await;
    version(&pool, DOCUMENT, 2, "2026-11-03T00:00:00Z").await;
    version(&pool, OTHER_DOCUMENT, 1, "2026-11-02T00:00:00Z").await;
    version(&pool, THIRD_DOCUMENT, 1, "2026-11-04T00:00:00Z").await;
    let listed = GalleryListing::Listed {
        team_id: TEAM,
        shared_by_listing: false,
    };
    records.set_listing(DOCUMENT, listed).await.unwrap();
    records.set_listing(OTHER_DOCUMENT, listed).await.unwrap();
    // Listed but in the trash.
    records.set_listing(THIRD_DOCUMENT, listed).await.unwrap();
    sqlx::query!(
        r#"UPDATE "Document" SET "deletedAt" = now() WHERE id = $1"#,
        THIRD_DOCUMENT
    )
    .execute(&pool)
    .await
    .unwrap();

    let gallery = records.listed_in_team(TEAM, 200).await.unwrap();
    assert_eq!(
        gallery
            .iter()
            .map(|entry| (
                entry.document_id.as_str(),
                entry.current_version,
                entry.remix_count
            ))
            .collect::<Vec<_>>(),
        vec![(DOCUMENT, 2, 1), (OTHER_DOCUMENT, 1, 0)]
    );
    assert_eq!(gallery[0].owner_id, OWNER);
    assert!(
        records
            .listed_in_team(OTHER_TEAM, 200)
            .await
            .unwrap()
            .is_empty()
    );

    // Listed in a team its owner is not on (they moved): no gallery shows it.
    records
        .set_listing(
            OTHER_DOCUMENT,
            GalleryListing::Listed {
                team_id: OTHER_TEAM,
                shared_by_listing: false,
            },
        )
        .await
        .unwrap();
    assert!(
        records
            .listed_in_team(OTHER_TEAM, 200)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(records.listed_in_team(TEAM, 200).await.unwrap().len(), 1);
    records.set_listing(OTHER_DOCUMENT, listed).await.unwrap();

    records
        .set_listing(DOCUMENT, GalleryListing::default())
        .await
        .unwrap();
    assert_eq!(
        records.listing(DOCUMENT).await.unwrap(),
        GalleryListing::default()
    );
    assert_eq!(records.listed_in_team(TEAM, 200).await.unwrap().len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_unshared_artifact_has_no_team_share_but_knows_its_owners_team(pool: PgPool) {
    let records = PgArtifactRecords::new(pool.clone());
    owner_in_team(&pool).await;
    artifact_document(&pool, DOCUMENT).await;
    // Every document gets its sharing row when it is created.
    let share_permission_id = uuid::Uuid::now_v7().to_string();
    sqlx::query!(
        r#"INSERT INTO "SharePermission" (id) VALUES ($1)"#,
        share_permission_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "DocumentPermission" ("documentId", "sharePermissionId") VALUES ($1, $2)"#,
        DOCUMENT,
        share_permission_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    let share = records.team_share(DOCUMENT).await.unwrap();

    assert_eq!(share.team_id, Some(TEAM));
    assert_eq!(share.level, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_listing_keeps_its_team_and_the_share_it_made(pool: PgPool) {
    let records = PgArtifactRecords::new(pool.clone());
    artifact_document(&pool, DOCUMENT).await;
    let listed = GalleryListing::Listed {
        team_id: TEAM,
        shared_by_listing: true,
    };

    records.set_listing(DOCUMENT, listed).await.unwrap();
    assert_eq!(records.listing(DOCUMENT).await.unwrap(), listed);

    records
        .set_listing(DOCUMENT, GalleryListing::Unlisted)
        .await
        .unwrap();
    assert_eq!(
        records.listing(DOCUMENT).await.unwrap(),
        GalleryListing::Unlisted
    );
}
