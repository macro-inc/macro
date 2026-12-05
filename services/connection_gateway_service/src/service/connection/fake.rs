use super::ConnectionRepo;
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

    async fn remove_orphaned_entry(&self, _entry: &StoredConnectionEntity) -> anyhow::Result<()> {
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
/// ones for chosen connection ids, and can hang every delete.
#[derive(Default)]
pub(crate) struct CleanupRepo {
    /// Connection ids of the orphaned rows deleted, in order.
    pub orphans_removed: tokio::sync::watch::Sender<Vec<String>>,
    /// Connection ids whose rows were deleted.
    pub connections_removed: std::sync::Mutex<Vec<String>>,
    /// Connection ids whose deletes fail.
    pub failing: Vec<&'static str>,
    /// Whether every delete waits forever.
    pub hanging: bool,
}

impl CleanupRepo {
    async fn delete(&self, connection_id: &str) -> anyhow::Result<()> {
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

    async fn remove_orphaned_entry(&self, entry: &StoredConnectionEntity) -> anyhow::Result<()> {
        self.delete(&entry.connection_id).await?;
        self.orphans_removed
            .send_modify(|removed| removed.push(entry.connection_id.clone()));
        Ok(())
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
