//! Private links in MacroDB.

use crate::domain::{
    models::{AppPath, NewPrivateLink, PrivateLinkError, PrivateLinkTarget, PrivateLinkToken},
    ports::PrivateLinkRepository,
};
use model_entity::EntityType;
use sqlx::PgPool;
use std::str::FromStr;

/// [`PrivateLinkRepository`] over the `private_links` table.
#[derive(Clone)]
pub struct PgPrivateLinkRepository {
    pool: PgPool,
}

impl PgPrivateLinkRepository {
    /// A repository over this pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn internal(error: sqlx::Error) -> PrivateLinkError {
    PrivateLinkError::Internal(rootcause::report!(error).into())
}

impl PrivateLinkRepository for PgPrivateLinkRepository {
    #[tracing::instrument(err, skip_all)]
    async fn find_token(
        &self,
        target: &PrivateLinkTarget,
    ) -> Result<Option<PrivateLinkToken>, PrivateLinkError> {
        let token = sqlx::query_scalar!(
            r#"
            SELECT token
            FROM private_links
            WHERE entity_type = $1 AND entity_id = $2 AND path = $3
            "#,
            target.entity_type.as_ref(),
            target.entity_id,
            target.path.as_str(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;

        token.as_deref().map(PrivateLinkToken::from_str).transpose()
    }

    #[tracing::instrument(err, skip_all)]
    async fn count_for_item(
        &self,
        entity_type: EntityType,
        entity_id: &str,
    ) -> Result<u64, PrivateLinkError> {
        let count = sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!"
            FROM private_links
            WHERE entity_type = $1 AND entity_id = $2
            "#,
            entity_type.as_ref(),
            entity_id,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(internal)?;

        Ok(count.unsigned_abs())
    }

    #[tracing::instrument(err, skip_all)]
    async fn insert(
        &self,
        link: &NewPrivateLink,
    ) -> Result<Option<PrivateLinkToken>, PrivateLinkError> {
        let token = sqlx::query_scalar!(
            r#"
            INSERT INTO private_links (token, entity_type, entity_id, path, created_by)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (entity_type, entity_id, path) DO NOTHING
            RETURNING token
            "#,
            link.token.as_str(),
            link.target.entity_type.as_ref(),
            link.target.entity_id,
            link.target.path.as_str(),
            link.created_by.0.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;

        token.as_deref().map(PrivateLinkToken::from_str).transpose()
    }

    #[tracing::instrument(err, skip_all)]
    async fn find(
        &self,
        token: &PrivateLinkToken,
    ) -> Result<Option<PrivateLinkTarget>, PrivateLinkError> {
        let row = sqlx::query!(
            r#"
            SELECT entity_type, entity_id, path
            FROM private_links
            WHERE token = $1
            "#,
            token.as_str(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;

        let Some(row) = row else {
            return Ok(None);
        };
        let entity_type = EntityType::from_str(&row.entity_type).map_err(|error| {
            PrivateLinkError::Internal(rootcause::report!(error).into())
        })?;

        Ok(Some(PrivateLinkTarget {
            entity_type,
            entity_id: row.entity_id,
            path: AppPath::from_stored(row.path),
        }))
    }
}

#[cfg(test)]
mod test;
