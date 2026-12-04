//! `home_widgets` in Postgres.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::{Map, Value};
use sqlx::PgPool;
use sqlx::types::Json;

use crate::domain::error::HomeWidgetError;
use crate::domain::models::{
    HomeWidget, MAX_STORED_HOME_WIDGETS, WidgetItem, WidgetSettings, WidgetSize,
};
use crate::domain::ports::HomeWidgetStore;

fn internal(error: impl std::error::Error + Send + Sync + 'static) -> HomeWidgetError {
    HomeWidgetError::Internal(rootcause::Report::new(error).into_dynamic())
}

/// Home widgets over a Postgres pool.
#[derive(Clone)]
pub struct PgHomeWidgets {
    pool: PgPool,
}

impl PgHomeWidgets {
    /// Widgets stored in `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// A stored height as the column holds it.
fn height_column(settings: &WidgetSettings) -> Result<Option<i32>, HomeWidgetError> {
    settings
        .height()
        .map(i32::try_from)
        .transpose()
        .map_err(internal)
}

/// A stored grid size as its two columns hold it: both or neither.
fn size_columns(settings: &WidgetSettings) -> (Option<i16>, Option<i16>) {
    settings.size().map_or((None, None), |size| {
        (
            Some(i16::from(size.columns())),
            Some(i16::from(size.rows())),
        )
    })
}

/// The grid size two stored columns hold.
fn stored_size(
    columns: Option<i16>,
    rows: Option<i16>,
) -> Result<Option<WidgetSize>, HomeWidgetError> {
    match (columns, rows) {
        (Some(columns), Some(rows)) => {
            let columns = u8::try_from(columns).map_err(internal)?;
            let rows = u8::try_from(rows).map_err(internal)?;
            WidgetSize::new(columns, rows).map(Some)
        }
        _ => Ok(None),
    }
}

impl HomeWidgetStore for PgHomeWidgets {
    async fn list(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<HomeWidget>, HomeWidgetError> {
        // Each widget names one item, so exactly one join finds it; a
        // widget whose item is in the trash stays stored and isn't listed.
        let rows = sqlx::query!(
            r#"
            SELECT w.document_id, w.database_id,
                   COALESCE(d.name, de.name) AS "name!",
                   COALESCE(d.owner, de.user_id) AS "owner!",
                   d."fileType" AS file_type,
                   w.scene, w.props AS "props: Json<Map<String, Value>>",
                   w.height, w.grid_columns, w.grid_rows, w.added_at
            FROM home_widgets w
            LEFT JOIN "Document" d ON d.id = w.document_id
            LEFT JOIN database_entities de ON de.database_id = w.database_id
            WHERE w.user_id = $1
              AND (
                  (d.id IS NOT NULL AND d."deletedAt" IS NULL)
                  OR (de.database_id IS NOT NULL AND de.trashed_at IS NULL)
              )
            ORDER BY w.position, w.added_at, w.item_id
            LIMIT $2
            "#,
            user.as_ref(),
            i64::from(MAX_STORED_HOME_WIDGETS),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(internal)?;

        rows.into_iter()
            .map(|row| {
                let item = match (row.document_id, row.database_id) {
                    (Some(document_id), _) => WidgetItem::Document(document_id),
                    (None, Some(database_id)) => WidgetItem::Database(database_id),
                    (None, None) => {
                        return Err(HomeWidgetError::Internal(
                            rootcause::report!("a stored widget names no item").into_dynamic(),
                        ));
                    }
                };
                let height = row
                    .height
                    .map(u32::try_from)
                    .transpose()
                    .map_err(internal)?;
                Ok(HomeWidget {
                    item,
                    name: row.name,
                    owner_id: row.owner,
                    file_type: row.file_type,
                    settings: WidgetSettings::new(row.scene, row.props.0, height)?
                        .with_size(stored_size(row.grid_columns, row.grid_rows)?),
                    added_at: row.added_at,
                })
            })
            .collect()
    }

    async fn add(
        &self,
        user: &MacroUserIdStr<'static>,
        item: &WidgetItem,
        settings: &WidgetSettings,
        now: DateTime<Utc>,
    ) -> Result<(), HomeWidgetError> {
        let (document_id, database_id) = match item {
            WidgetItem::Document(id) => (Some(id.as_str()), None),
            WidgetItem::Database(id) => (None, Some(*id)),
        };
        let (grid_columns, grid_rows) = size_columns(settings);

        // One person's adds take turns, so two at once can't both pass the
        // count below and keep a row the list never reads.
        let mut tx = self.pool.begin().await.map_err(internal)?;
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended('home-widgets:' || $1, 0))",
            user.as_ref(),
        )
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        sqlx::query!(
            r#"
            INSERT INTO home_widgets
                (user_id, document_id, database_id, position, scene, props, height,
                 grid_columns, grid_rows, added_at)
            SELECT $1, $2, $3,
                   COALESCE(
                       (SELECT max(position) + 1 FROM home_widgets WHERE user_id = $1),
                       0
                   ),
                   $4, $5, $6, $7, $8, $9
            -- The rows a person keeps, shown or not, stay within what the
            -- list reads, so every widget can be found to remove.
            WHERE (SELECT count(*) FROM home_widgets WHERE user_id = $1) < $10
            ON CONFLICT (user_id, item_id) DO NOTHING
            "#,
            user.as_ref(),
            document_id,
            database_id,
            settings.scene(),
            Json(settings.props()) as _,
            height_column(settings)?,
            grid_columns,
            grid_rows,
            now,
            i64::from(MAX_STORED_HOME_WIDGETS),
        )
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        Ok(())
    }

    async fn update(
        &self,
        user: &MacroUserIdStr<'static>,
        item_id: &str,
        settings: &WidgetSettings,
    ) -> Result<bool, HomeWidgetError> {
        let (grid_columns, grid_rows) = size_columns(settings);
        let result = sqlx::query!(
            r#"
            UPDATE home_widgets
            SET scene = $3, props = $4, height = $5, grid_columns = $6, grid_rows = $7
            WHERE user_id = $1 AND item_id = $2
            "#,
            user.as_ref(),
            item_id,
            settings.scene(),
            Json(settings.props()) as _,
            height_column(settings)?,
            grid_columns,
            grid_rows,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(result.rows_affected() > 0)
    }

    async fn remove(
        &self,
        user: &MacroUserIdStr<'static>,
        item_id: &str,
    ) -> Result<(), HomeWidgetError> {
        sqlx::query!(
            "DELETE FROM home_widgets WHERE user_id = $1 AND item_id = $2",
            user.as_ref(),
            item_id,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(())
    }

    async fn reorder(
        &self,
        user: &MacroUserIdStr<'static>,
        item_ids: &[String],
    ) -> Result<(), HomeWidgetError> {
        // Number every widget of the person again: the named ones first, in
        // the order given, then the rest in their current order.
        sqlx::query!(
            r#"
            UPDATE home_widgets w
            SET position = ordered.position
            FROM (
                SELECT stored.item_id,
                       (row_number() OVER (
                           ORDER BY named.ord NULLS LAST, stored.position,
                                    stored.added_at, stored.item_id
                       ) - 1)::integer AS position
                FROM home_widgets stored
                LEFT JOIN unnest($2::text[]) WITH ORDINALITY AS named (item_id, ord)
                    ON named.item_id = stored.item_id
                WHERE stored.user_id = $1
            ) ordered
            WHERE w.user_id = $1
              AND w.item_id = ordered.item_id
              AND w.position IS DISTINCT FROM ordered.position
            "#,
            user.as_ref(),
            item_ids,
        )
        .execute(&self.pool)
        .await
        .map_err(internal)?;
        Ok(())
    }
}
