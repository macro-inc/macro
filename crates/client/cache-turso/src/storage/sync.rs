//! Streamed-sync lane state and lane membership, wiped with the records.

use super::*;
use cache_core::store::SyncStorage;
use cache_core::sync::SyncLaneRow;

pub(super) const CREATE_SCHEMA: [&str; 3] = [
    "CREATE TABLE sync_lanes (id TEXT PRIMARY KEY, state TEXT NOT NULL)",
    "CREATE TABLE sync_members (lane TEXT NOT NULL, record_key TEXT NOT NULL, PRIMARY KEY (lane, record_key))",
    // Deleting a record drops its member rows by key.
    "CREATE INDEX sync_members_record_key_idx ON sync_members(record_key)",
];

pub(super) const TABLES: [&str; 2] = ["sync_lanes", "sync_members"];

pub(super) const NAMED_INDEXES: [&str; 1] = ["sync_members_record_key_idx"];

const LANES_SELECT: &str = "SELECT id, state FROM sync_lanes ORDER BY id";
const LANE_UPSERT: &str = "INSERT INTO sync_lanes (id, state) VALUES (?1, ?2) ON CONFLICT (id) DO UPDATE SET state = excluded.state";
/// One member row; [`write_lane`] inserts many per statement.
const MEMBER_INSERT: &str =
    "INSERT INTO sync_members (lane, record_key) VALUES (?1, ?2) ON CONFLICT DO NOTHING";
const MEMBERS_SELECT: &str = "SELECT record_key FROM sync_members WHERE lane = ?1";
const MEMBER_DELETE: &str = "DELETE FROM sync_members WHERE record_key = ?1";

pub(super) const VALIDATED_SQL: [&str; 5] = [
    LANES_SELECT,
    LANE_UPSERT,
    MEMBER_INSERT,
    MEMBERS_SELECT,
    MEMBER_DELETE,
];

/// Upserts a lane row and adds `members` to it, inside the caller's transaction.
fn write_lane(
    connection: &Db,
    row: &SyncLaneRow,
    members: &[EntityKey<'static>],
) -> Result<(), TursoStorageError> {
    driver::execute(
        connection,
        LANE_UPSERT,
        vec![text(&row.id), text(&row.state)],
    )?;
    // A page's members go in a few multi-row statements (`insert_batches`
    // sizes), not one per key; a key already a member stays as it is.
    let mut members = members.iter();
    for size in insert_batches(members.len()) {
        let sql = member_insert(size);
        let values = members
            .by_ref()
            .take(size)
            .flat_map(|key| [text(&row.id), text(key.as_ref())])
            .collect();
        driver::execute(connection, &sql, values)?;
    }
    Ok(())
}

/// One statement inserting `size` members, each `(lane, record_key)`.
fn member_insert(size: usize) -> Sql {
    let member = crate::sql!("({placeholders})", placeholders = Sql::placeholders(2));
    let mut sql = Sql::new();
    sql.push("INSERT INTO sync_members (lane, record_key) VALUES ")
        .push(Sql::repeat(&member, size, ", "))
        .push(" ON CONFLICT DO NOTHING");
    sql
}

/// Reads the columns of `sync_members`' record-key index.
fn member_index_info() -> Sql {
    crate::sql!("PRAGMA index_info('{index}')", index = NAMED_INDEXES[0])
}

/// Drops deleted records from every lane's members, inside the caller's
/// transaction, so a record listed again after its deletion reads as one no
/// lane delivered.
pub(super) fn delete_members(connection: &Db, keys: &[RecordKey]) -> Result<(), TursoStorageError> {
    let mut statement = driver::prepare(connection, MEMBER_DELETE)?;
    for key in keys {
        driver::execute_prepared(
            &mut statement,
            vec![text(&format!("{}:{}", key.typename, key.id))],
        )?;
    }
    Ok(())
}

/// Removes every lane row and member with the rest of the cache.
pub(super) fn clear(connection: &Db) -> Result<(), TursoStorageError> {
    driver::execute(connection, "DELETE FROM sync_members", Vec::new())?;
    driver::execute(connection, "DELETE FROM sync_lanes", Vec::new())?;
    Ok(())
}

/// Validates the frozen sync tables, their columns, and their key indexes.
pub(super) fn validate_schema(connection: &Db) -> Result<(), TursoStorageError> {
    let column = |name, declared_type, not_null, primary_key_position| ColumnSpec {
        name,
        declared_type,
        not_null,
        default_zero: false,
        primary_key_position,
    };
    validate_table_columns(
        connection,
        "sync_lanes",
        &[
            column("id", "TEXT", false, 1),
            column("state", "TEXT", true, 0),
        ],
    )?;
    validate_table_columns(
        connection,
        "sync_members",
        &[
            column("lane", "TEXT", true, 1),
            column("record_key", "TEXT", true, 2),
        ],
    )?;
    validate_table_indexes(connection, "sync_lanes", &[(0, "id")])?;
    validate_member_indexes(connection)?;
    for table in TABLES {
        validate_table_constraints(connection, table, false)?;
        validate_no_foreign_keys(connection, table)?;
    }
    Ok(())
}

/// `sync_members` has its primary key and the record-key index, nothing else.
fn validate_member_indexes(connection: &Db) -> Result<(), TursoStorageError> {
    let indexes = driver::query(connection, "PRAGMA index_list('sync_members')", Vec::new())
        .map_err(TursoStorageError::initialization)?;
    let origin = |row: &[Value]| required_text(row, 3).ok();
    let primary = indexes
        .iter()
        .find(|row| row.len() == 5 && origin(row).as_deref() == Some("pk"));
    let by_key = indexes.iter().find(|row| {
        row.len() == 5
            && required_text(row, 1).ok().as_deref() == Some(NAMED_INDEXES[0])
            && required_i64(row, 2).ok() == Some(0)
            && origin(row).as_deref() == Some("c")
    });
    let (Some(primary), Some(_)) = (primary, by_key) else {
        return Err(compatibility());
    };
    if indexes.len() != 2 {
        return Err(compatibility());
    }
    validate_primary_index(connection, primary, &[(0, "lane"), (1, "record_key")])?;
    let columns = driver::query(connection, &member_index_info(), Vec::new())
        .map_err(TursoStorageError::initialization)?;
    match columns.as_slice() {
        [column]
            if column.len() == 3
                && required_text(column, 2).ok().as_deref() == Some("record_key") =>
        {
            Ok(())
        }
        _ => Err(compatibility()),
    }
}

impl SyncStorage for TursoStorage {
    async fn load_sync_lanes(&self) -> Result<Vec<SyncLaneRow>, Self::Error> {
        self.require_healthy()?;
        let connection = self.connection();
        let result = driver::read_transaction(&connection, || {
            driver::query(&connection, LANES_SELECT, Vec::new())?
                .iter()
                .map(|row| {
                    Ok(SyncLaneRow {
                        id: required_text(row, 0)?,
                        state: required_text(row, 1)?,
                    })
                })
                .collect()
        });
        self.latch_result(result)
    }

    async fn save_sync_lane(
        &mut self,
        row: SyncLaneRow,
        members: Vec<EntityKey<'static>>,
    ) -> Result<(), Self::Error> {
        self.require_healthy()?;
        let connection = self.connection();
        let result = driver::write_transaction(&connection, driver::Durability::Cache, || {
            write_lane(&connection, &row, &members)
        });
        self.latch_result(result)
    }

    async fn write_sync_page(
        &mut self,
        records: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
        lane: SyncLaneRow,
        members: Vec<EntityKey<'static>>,
    ) -> Result<(), Self::Error> {
        self.require_healthy()?;
        let result = (|| {
            let mut entries = prepare_records(records)?;
            let connection = self.connection();
            driver::write_transaction(&connection, driver::Durability::Cache, || {
                self.insert_records(&connection, &mut entries)?;
                write_derived_rows(&connection, &entries)?;
                write_projection_mutations(&connection, projections)?;
                write_lane(&connection, &lane, &members)
            })
        })();
        self.latch_result(result)
    }

    async fn load_sync_members(
        &self,
        lanes: &[String],
    ) -> Result<Vec<EntityKey<'static>>, Self::Error> {
        self.require_healthy()?;
        let connection = self.connection();
        let result = driver::read_transaction(&connection, || {
            let mut keys = BTreeSet::new();
            for lane in lanes {
                for row in driver::query(&connection, MEMBERS_SELECT, vec![text(lane)])? {
                    keys.insert(EntityKey(required_text(&row, 0)?.into()));
                }
            }
            Ok(keys.into_iter().collect())
        });
        self.latch_result(result)
    }

    async fn put_batch_forgetting_sync(
        &mut self,
        records: Vec<(EntityKey<'static>, Record)>,
    ) -> Result<(), Self::Error> {
        self.require_healthy()?;
        let result = (|| {
            let mut entries = prepare_records(records)?;
            let connection = self.connection();
            // It carries the permission marker of a retirement, which
            // recovery after a crash must find (`put_batch_durable`).
            driver::write_transaction(&connection, driver::Durability::Durable, || {
                self.insert_records(&connection, &mut entries)?;
                write_derived_rows(&connection, &entries)?;
                clear(&connection)
            })
        })();
        self.latch_result(result)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod test;
