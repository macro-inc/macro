//! Gallery listings in the `artifacts` table, and the team share they make.

use model_entity::EntityType;
use share_permission_db_utils::team_share;

use super::{PgArtifactRecords, internal};
use crate::domain::error::ArtifactError;
use crate::domain::gallery::models::{GalleryEntry, GalleryListing, TeamShare};
use crate::domain::gallery::ports::GalleryListings;
use crate::domain::models::VersionNumber;

impl GalleryListings for PgArtifactRecords {
    async fn listing(&self, document_id: &str) -> Result<GalleryListing, ArtifactError> {
        let row = sqlx::query!(
            r#"
            SELECT gallery_team_id, gallery_team_share FROM artifacts
            WHERE document_id = $1 AND gallery
            "#,
            document_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;
        // The table's check holds a listed row to a team.
        Ok(
            match row.and_then(|row| Some((row.gallery_team_id?, row.gallery_team_share))) {
                Some((team_id, shared_by_listing)) => GalleryListing::Listed {
                    team_id,
                    shared_by_listing,
                },
                None => GalleryListing::Unlisted,
            },
        )
    }

    async fn set_listing(
        &self,
        document_id: &str,
        listing: GalleryListing,
    ) -> Result<(), ArtifactError> {
        let (listed, team_id, shared_by_listing) = match listing {
            GalleryListing::Listed {
                team_id,
                shared_by_listing,
            } => (true, Some(team_id), shared_by_listing),
            GalleryListing::Unlisted => (false, None, false),
        };
        // An artifact made before its row existed gets one here.
        sqlx::query!(
            r#"
            INSERT INTO artifacts (document_id, gallery, gallery_team_id, gallery_team_share)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (document_id) DO UPDATE
            SET gallery = EXCLUDED.gallery,
                gallery_team_id = EXCLUDED.gallery_team_id,
                gallery_team_share = EXCLUDED.gallery_team_share
            "#,
            document_id,
            listed,
            team_id,
            shared_by_listing,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(())
    }

    async fn team_share(&self, document_id: &str) -> Result<TeamShare, ArtifactError> {
        // The canonical team share and the owner's current team, read under
        // the team-share guard as the documents domain reads them.
        let entity = EntityType::Document.with_entity_str(document_id);
        let mut transaction = self.pool.begin().await.map_err(internal)?;
        let facts = team_share::load_facts(&mut transaction, &entity)
            .await
            .map_err(|error| internal(anyhow::anyhow!("{error:?}")))?;
        transaction.commit().await.map_err(internal)?;
        Ok(TeamShare {
            team_id: facts.owner_team_id,
            level: facts.current.map(|grant| grant.level.into()),
        })
    }

    async fn listed_in_team(
        &self,
        team_id: uuid::Uuid,
        limit: u32,
    ) -> Result<Vec<GalleryEntry>, ArtifactError> {
        // The team's listings, through the partial index on the team they
        // were listed in, kept while their owner is still on it (`owner_team`,
        // as a team link finds the team). Remixes are counted for the page
        // shown only.
        let rows = sqlx::query!(
            r#"
            SELECT
                listed.document_id,
                listed.name,
                listed.owner_id,
                listed.current_version AS "current_version!",
                listed.updated_at AS "updated_at!",
                (
                    SELECT count(*) FROM artifacts remix
                    WHERE remix.remixed_from_document_id = listed.document_id
                ) AS "remix_count!"
            FROM (
                SELECT
                    a.document_id,
                    d.name,
                    d.owner AS owner_id,
                    current.number AS current_version,
                    current.created_at AS updated_at
                FROM artifacts a
                JOIN "Document" d ON d.id = a.document_id
                CROSS JOIN LATERAL (
                    SELECT v.number, v.created_at
                    FROM artifact_versions v
                    WHERE v.document_id = a.document_id
                    ORDER BY v.number DESC
                    LIMIT 1
                ) current
                WHERE a.gallery
                  AND a.gallery_team_id = $1
                  AND d."deletedAt" IS NULL
                  AND EXISTS (SELECT 1 FROM owner_team(d.owner) ot WHERE ot.team_id = $1)
                ORDER BY current.created_at DESC
                LIMIT $2
            ) listed
            ORDER BY listed.updated_at DESC
            "#,
            team_id,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(internal)?;
        rows.into_iter()
            .map(|row| {
                Ok(GalleryEntry {
                    document_id: row.document_id,
                    name: row.name,
                    owner_id: row.owner_id,
                    current_version: VersionNumber::try_from(row.current_version)
                        .map_err(internal)?,
                    updated_at: row.updated_at,
                    remix_count: u32::try_from(row.remix_count).map_err(internal)?,
                })
            })
            .collect()
    }
}
