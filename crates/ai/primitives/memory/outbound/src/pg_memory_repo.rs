#[cfg(test)]
mod test;

use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use memory_core::{Memory, MemoryRepo, Result, ports::MemoryRecord};
use sqlx::PgPool;

#[derive(Clone)]
pub struct PgMemoryRepo {
    pub(super) inner: PgPool,
}

impl PgMemoryRepo {
    pub fn new(inner: PgPool) -> Self {
        PgMemoryRepo { inner }
    }
}

impl MemoryRepo for PgMemoryRepo {
    async fn save_memory(&self, memory: &Memory, user: MacroUserIdStr<'_>) -> Result<Uuid> {
        let id = macro_uuid::generate_uuid_v7();
        let row = sqlx::query!(
            r#"
            INSERT INTO memory (id, user_id, memory)
            VALUES ($1, $2, $3)
            ON CONFLICT (user_id) DO UPDATE
            SET memory = EXCLUDED.memory,
                updated_at = NOW()
            RETURNING id
            "#,
            id,
            user.as_ref(),
            memory,
        )
        .fetch_one(&self.inner)
        .await
        .db()?;

        Ok(row.id)
    }

    async fn get_latest_memory(&self, user: MacroUserIdStr<'_>) -> Result<Option<MemoryRecord>> {
        let row = sqlx::query!(
            r#"
            SELECT memory, updated_at as "updated_at!"
            FROM memory
            WHERE user_id = $1
            ORDER BY updated_at DESC
            LIMIT 1
            "#,
            user.as_ref(),
        )
        .fetch_optional(&self.inner)
        .await
        .db()?;

        Ok(row.map(|r| MemoryRecord {
            memory: r.memory,
            updated_at: r.updated_at,
        }))
    }

    async fn get_memory_by_id(&self, user: MacroUserIdStr<'_>, id: Uuid) -> Result<Memory> {
        let row = sqlx::query!(
            r#"
            SELECT memory
            FROM memory
            WHERE id = $1 AND user_id = $2
            "#,
            id,
            user.as_ref(),
        )
        .fetch_optional(&self.inner)
        .await
        .db()?
        .ok_or(memory_core::MemoryError::NoGeneration)?;

        Ok(row.memory)
    }
}

/// Maps sqlx results into the domain error. The domain error stays sqlx-free;
/// this adapter owns the mapping, and the raw sqlx error travels inside the
/// report.
pub(crate) trait DbResult<T> {
    /// The result with a sqlx error as [`memory_core::MemoryError::Db`].
    fn db(self) -> Result<T>;
}

impl<T> DbResult<T> for std::result::Result<T, sqlx::Error> {
    fn db(self) -> Result<T> {
        self.map_err(|e| memory_core::MemoryError::Db(rootcause::report!(e).into_dynamic()))
    }
}

#[cfg(test)]
mod composed_test;
