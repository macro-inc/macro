//! [`DocumentKinds`] over MacroDB's `Document` and `document_sub_type`.

#[cfg(test)]
mod test;

use sqlx::PgPool;

use agent_permissions_core::handle::{DocumentClass, DocumentKinds};

/// Reads a document's real class by its primary key.
#[derive(Clone)]
pub struct PgDocumentKinds {
    pool: PgPool,
}

impl PgDocumentKinds {
    /// Read from `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl DocumentKinds for PgDocumentKinds {
    type Err = sqlx::Error;

    #[tracing::instrument(skip(self), err)]
    async fn class_of(&self, document_id: &str) -> Result<Option<DocumentClass>, sqlx::Error> {
        // Both lookups are by primary key.
        let row = sqlx::query!(
            r#"
            SELECT d."fileType" AS file_type,
                   EXISTS (
                       SELECT 1 FROM document_sub_type st
                       WHERE st.document_id = d.id AND st.sub_type = 'task'
                   ) AS "task!"
            FROM "Document" d
            WHERE d.id = $1
            "#,
            document_id,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| DocumentClass::of(row.file_type.as_deref(), row.task)))
    }
}
