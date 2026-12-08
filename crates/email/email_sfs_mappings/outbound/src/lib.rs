//! The Postgres store behind `email_sfs_mappings_core`'s port.
#![deny(missing_docs)]

mod mappings;

use email_sfs_mappings_core::SfsMappingStore;
use sqlx::PgPool;
use std::collections::{HashMap, HashSet};

/// Stores mappings in `email_sfs_mappings`.
#[derive(Clone, Debug)]
pub struct PgSfsMappings {
    pool: PgPool,
}

impl PgSfsMappings {
    /// A store over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl SfsMappingStore for PgSfsMappings {
    type Err = sqlx::Error;

    async fn fetch_sfs_mapping(&self, source: &str) -> Result<Option<String>, Self::Err> {
        mappings::fetch_sfs_mapping(&self.pool, source).await
    }

    async fn fetch_sfs_mappings(
        &self,
        sources: &HashSet<String>,
    ) -> Result<HashMap<String, String>, Self::Err> {
        mappings::fetch_sfs_mappings(&self.pool, sources).await
    }

    async fn insert_sfs_mappings(
        &self,
        mappings: &HashMap<String, String>,
    ) -> Result<u64, Self::Err> {
        mappings::insert_sfs_mappings(&self.pool, mappings).await
    }
}
