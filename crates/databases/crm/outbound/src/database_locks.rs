//! Locks a CRM write takes on Macro database tables it changes through the
//! databases write path, in the order that path's writers take them.

use sqlx::PgConnection;
use uuid::Uuid;

/// Lock `tables` as their writers do: each database's row FOR SHARE, in id
/// order, then the tables' version rows FOR UPDATE, which every writing
/// batch holds until it commits.
pub(crate) async fn lock_tables(
    conn: &mut PgConnection,
    tables: &[Uuid],
) -> Result<(), sqlx::Error> {
    if tables.is_empty() {
        return Ok(());
    }
    sqlx::query_scalar!(
        "SELECT id FROM databases WHERE id = ANY(SELECT database_id FROM database_tables WHERE id = ANY($1)) ORDER BY id FOR SHARE",
        tables,
    )
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query_scalar!(
        "SELECT id FROM database_tables WHERE id = ANY($1) ORDER BY id FOR UPDATE",
        tables,
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(())
}
