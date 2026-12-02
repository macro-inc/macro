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
            "SELECT gallery, gallery_team_share FROM artifacts WHERE document_id = $1",
            document_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;
        Ok(row
            .map(|row| GalleryListing {
                listed: row.gallery,
                shared_by_listing: row.gallery_team_share,
            })
            .unwrap_or_default())
    }

    async fn set_listing(
        &self,
        document_id: &str,
        listing: GalleryListing,
    ) -> Result<(), ArtifactError> {
        // An artifact made before its row existed gets one here.
        sqlx::query!(
            r#"
            INSERT INTO artifacts (document_id, gallery, gallery_team_share) VALUES ($1, $2, $3)
            ON CONFLICT (document_id) DO UPDATE
            SET gallery = EXCLUDED.gallery, gallery_team_share = EXCLUDED.gallery_team_share
            "#,
            document_id,
            listing.listed,
            listing.shared_by_listing,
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
        // Every listed artifact, through the partial index that holds only
        // them, kept when its owner is on the team, the way a team link
        // finds the team (`owner_team`). The `OFFSET 0` fence keeps the
        // listed artifacts the driving side: left to estimates, the planner
        // can start from every live document and test each owner's team.
        let rows = sqlx::query!(
            r#"
            SELECT
                a.document_id,
                d.name,
                d.owner AS owner_id,
                current.number AS "current_version!",
                current.created_at AS "updated_at!",
                (
                    SELECT count(*) FROM artifacts remix
                    WHERE remix.remixed_from_document_id = a.document_id
                ) AS "remix_count!"
            FROM (SELECT document_id FROM artifacts WHERE gallery OFFSET 0) a
            JOIN "Document" d ON d.id = a.document_id
            CROSS JOIN LATERAL (
                SELECT v.number, v.created_at
                FROM artifact_versions v
                WHERE v.document_id = a.document_id
                ORDER BY v.number DESC
                LIMIT 1
            ) current
            WHERE d."deletedAt" IS NULL
              AND EXISTS (SELECT 1 FROM owner_team(d.owner) ot WHERE ot.team_id = $1)
            ORDER BY current.created_at DESC
            LIMIT $2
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
