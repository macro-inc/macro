use super::{ConnectionRepo, OrphanRemoval};
use crate::model::{
    connection::StoredConnectionEntity,
    tracking::{EntityConnection, UserEntityConnection},
};
use async_trait::async_trait;
use model_entity::Entity;

/// A repository for tests that touch no rows but the deletes a dropped
/// connection makes, which succeed.
pub(crate) struct UnusedRepo;

#[async_trait]
impl ConnectionRepo for UnusedRepo {
    async fn insert_connection_entry(
        &self,
        _connection: UserEntityConnection<'_>,
    ) -> anyhow::Result<StoredConnectionEntity> {
        unimplemented!()
    }

    async fn get_entries_by_entity(
        &self,
        _entity: &Entity<'_>,
    ) -> anyhow::Result<Vec<StoredConnectionEntity>> {
        unimplemented!()
    }

    async fn get_entries_by_connection_id(
        &self,
        _connection_id: &str,
    ) -> anyhow::Result<Vec<StoredConnectionEntity>> {
        unimplemented!()
    }

    async fn get_connection(&self, _connection_id: &str) -> anyhow::Result<StoredConnectionEntity> {
        unimplemented!()
    }

    async fn get_entry_for_connection_entity(
        &self,
        _entity: EntityConnection<'_>,
    ) -> anyhow::Result<Option<StoredConnectionEntity>> {
        unimplemented!()
    }

    async fn remove_all_entries_for_by_connection_id(
        &self,
        _connection_id: &str,
    ) -> anyhow::Result<()> {
        Ok(())
    }

    async fn remove_entity(&self, _entity: &EntityConnection<'_>) -> anyhow::Result<()> {
        unimplemented!()
    }

    async fn remove_orphaned_entry(
        &self,
        _entry: &StoredConnectionEntity,
    ) -> anyhow::Result<OrphanRemoval> {
        unimplemented!()
    }

    async fn update_last_entity_ping(
        &self,
        _entity: &EntityConnection<'_>,
        _timestamp: u64,
    ) -> anyhow::Result<Option<StoredConnectionEntity>> {
        unimplemented!()
    }

    async fn update_user_connection_last_ping(
        &self,
        _connection_id: &str,
        _user: &str,
        _timestamp: u64,
    ) -> anyhow::Result<()> {
        unimplemented!()
    }
}

/// Deletes rows for tests of cleanup: records every delete, can fail the
/// ones for chosen connection ids, and can hold or hang every delete. Also
/// records each new socket's row, so a test can see which sockets wrote one,
/// or fails every insert.
#[derive(Default)]
pub(crate) struct CleanupRepo {
    /// Connection ids whose row a new socket wrote.
    pub connections_inserted: std::sync::Mutex<Vec<String>>,
    /// Connection ids of the orphaned rows deleted, in order.
    pub orphans_removed: tokio::sync::watch::Sender<Vec<String>>,
    /// Connection ids whose rows were deleted.
    pub connections_removed: std::sync::Mutex<Vec<String>>,
    /// Connection ids whose deletes fail.
    pub failing: Vec<&'static str>,
    /// Connection ids whose orphaned rows changed since they were read.
    pub superseded: Vec<&'static str>,
    /// Whether every delete waits forever.
    pub hanging: bool,
    /// Every delete waits until this reads `true`.
    pub gate: Option<tokio::sync::watch::Receiver<bool>>,
    /// How many deletes have started.
    pub entered: tokio::sync::watch::Sender<usize>,
    /// Runs inside every insert, which then fails without writing a row.
    pub failing_insert: Option<Box<dyn Fn() + Send + Sync>>,
}

impl CleanupRepo {
    async fn delete(&self, connection_id: &str) -> anyhow::Result<()> {
        self.entered.send_modify(|entered| *entered += 1);
        if let Some(gate) = &self.gate {
            gate.clone().wait_for(|open| *open).await?;
        }
        if self.hanging {
            std::future::pending::<()>().await;
        }
        if self.failing.contains(&connection_id) {
            anyhow::bail!("delete failed");
        }
        Ok(())
    }
}

#[async_trait]
impl ConnectionRepo for CleanupRepo {
    async fn insert_connection_entry(
        &self,
        connection: UserEntityConnection<'_>,
    ) -> anyhow::Result<StoredConnectionEntity> {
        if let Some(during) = &self.failing_insert {
            during();
            anyhow::bail!("insert failed");
        }
        self.connections_inserted
            .lock()
            .unwrap()
            .push(connection.extra.connection_id.to_string());
        Ok(StoredConnectionEntity::new(
            connection,
            connection_gateway_models::fanout::GatewayId::from("gateway"),
        ))
    }

    async fn get_entries_by_entity(
        &self,
        _entity: &Entity<'_>,
    ) -> anyhow::Result<Vec<StoredConnectionEntity>> {
        unimplemented!()
    }

    async fn get_entries_by_connection_id(
        &self,
        _connection_id: &str,
    ) -> anyhow::Result<Vec<StoredConnectionEntity>> {
        unimplemented!()
    }

    async fn get_connection(&self, _connection_id: &str) -> anyhow::Result<StoredConnectionEntity> {
        unimplemented!()
    }

    async fn get_entry_for_connection_entity(
        &self,
        _entity: EntityConnection<'_>,
    ) -> anyhow::Result<Option<StoredConnectionEntity>> {
        unimplemented!()
    }

    async fn remove_all_entries_for_by_connection_id(
        &self,
        connection_id: &str,
    ) -> anyhow::Result<()> {
        self.delete(connection_id).await?;
        self.connections_removed
            .lock()
            .unwrap()
            .push(connection_id.to_owned());
        Ok(())
    }

    async fn remove_entity(&self, _entity: &EntityConnection<'_>) -> anyhow::Result<()> {
        unimplemented!()
    }

    async fn remove_orphaned_entry(
        &self,
        entry: &StoredConnectionEntity,
    ) -> anyhow::Result<OrphanRemoval> {
        self.delete(&entry.connection_id).await?;
        if self.superseded.contains(&entry.connection_id.as_str()) {
            return Ok(OrphanRemoval::Superseded);
        }
        self.orphans_removed
            .send_modify(|removed| removed.push(entry.connection_id.clone()));
        Ok(OrphanRemoval::Deleted)
    }

    async fn update_last_entity_ping(
        &self,
        _entity: &EntityConnection<'_>,
        _timestamp: u64,
    ) -> anyhow::Result<Option<StoredConnectionEntity>> {
        unimplemented!()
    }

    async fn update_user_connection_last_ping(
        &self,
        _connection_id: &str,
        _user: &str,
        _timestamp: u64,
    ) -> anyhow::Result<()> {
        unimplemented!()
    }
}
