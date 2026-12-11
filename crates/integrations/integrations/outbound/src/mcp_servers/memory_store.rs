//! An in-memory [`McpServerStore`] for the sources' tests.

use crate::mcp_servers::models::{MacroUserIdStr, McpServerRecord};
use crate::mcp_servers::store::McpServerStore;
use std::sync::Mutex;

/// Rows keyed by user and URL as stored, like the `mcp_servers` table.
#[derive(Default)]
pub struct MemoryStore {
    rows: Mutex<Vec<McpServerRecord>>,
}

impl MemoryStore {
    /// A store holding `rows`.
    pub fn holding(rows: Vec<McpServerRecord>) -> Self {
        Self {
            rows: Mutex::new(rows),
        }
    }

    /// Every stored row.
    pub fn rows(&self) -> Vec<McpServerRecord> {
        self.rows.lock().unwrap().clone()
    }
}

impl McpServerStore for MemoryStore {
    type Err = anyhow::Error;

    async fn save(&self, record: &McpServerRecord) -> Result<(), Self::Err> {
        let mut rows = self.rows.lock().unwrap();
        let previous = rows
            .iter()
            .find(|row| row.user_id == record.user_id && row.url == record.url)
            .cloned();
        rows.retain(|row| !(row.user_id == record.user_id && row.url == record.url));
        let mut record = record.clone();
        // Mirror PgServerRepo::save: setting OAuth credentials clears static_auth,
        // setting static_auth clears OAuth credentials, and setting neither keeps
        // whatever was stored.
        if record.credentials.is_some() {
            record.static_auth = None;
        } else if record.static_auth.is_some() {
            record.credentials = None;
        } else if let Some(prev) = &previous {
            record.credentials = prev.credentials.clone();
            record.static_auth = prev.static_auth.clone();
        }
        if record.icon_url.is_none() {
            record.icon_url = previous.and_then(|prev| prev.icon_url);
        }
        rows.push(record);
        Ok(())
    }

    async fn clear_static_auth(
        &self,
        user_id: &MacroUserIdStr<'static>,
        server_url: &str,
    ) -> Result<(), Self::Err> {
        let mut rows = self.rows.lock().unwrap();
        if let Some(row) = rows
            .iter_mut()
            .find(|row| row.user_id == *user_id && row.url == server_url)
        {
            row.static_auth = None;
        }
        Ok(())
    }

    async fn load(
        &self,
        user_id: &MacroUserIdStr<'static>,
        server_url: &str,
    ) -> Result<Option<McpServerRecord>, Self::Err> {
        Ok(self
            .rows()
            .into_iter()
            .find(|row| row.user_id == *user_id && row.url == server_url))
    }

    async fn delete(
        &self,
        user_id: &MacroUserIdStr<'static>,
        server_url: &str,
    ) -> Result<(), Self::Err> {
        self.rows
            .lock()
            .unwrap()
            .retain(|row| !(row.user_id == *user_id && row.url == server_url));
        Ok(())
    }

    async fn list(
        &self,
        user_id: &MacroUserIdStr<'static>,
    ) -> Result<Vec<McpServerRecord>, Self::Err> {
        Ok(self
            .rows()
            .into_iter()
            .filter(|row| row.user_id == *user_id)
            .collect())
    }
}
