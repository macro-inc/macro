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
    async fn get_or_create(
        &self,
        link: &NewPrivateLink,
    ) -> Result<PrivateLinkToken, PrivateLinkError> {
        // The no-op update makes RETURNING hand back the existing row's token
        // when the target already has a link.
        let token = sqlx::query_scalar!(
            r#"
            INSERT INTO private_links (token, entity_type, entity_id, path, created_by)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (entity_type, entity_id, path)
                DO UPDATE SET entity_type = EXCLUDED.entity_type
            RETURNING token
            "#,
            link.token.as_str(),
            link.target.entity_type.as_ref(),
            link.target.entity_id,
            link.target.path.as_str(),
            link.created_by.0.as_ref(),
        )
        .fetch_one(&self.pool)
        .await
        .map_err(internal)?;

        PrivateLinkToken::from_str(&token)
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
