//! The Postgres store behind `email_sfs_mappings_core`'s port.
#![deny(missing_docs)]

mod mappings;

use email_sfs_mappings_core::SfsMappingStore;
use sqlx::PgPool;
use std::collections::{HashMap, HashSet};

/// A failed read or write of the store.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The database refused or failed the query.
    #[error("{0}")]
    Internal(rootcause::Report),
}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        Self::Internal(rootcause::Report::new(error).into_dynamic())
    }
}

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
    type Err = Error;

    async fn fetch_sfs_mapping(&self, source: &str) -> Result<Option<String>, Self::Err> {
        Ok(mappings::fetch_sfs_mapping(&self.pool, source).await?)
    }

    async fn fetch_sfs_mappings(
        &self,
        sources: &HashSet<String>,
    ) -> Result<HashMap<String, String>, Self::Err> {
        Ok(mappings::fetch_sfs_mappings(&self.pool, sources).await?)
    }

    async fn insert_sfs_mappings(
        &self,
        mappings: &HashMap<String, String>,
    ) -> Result<u64, Self::Err> {
        Ok(mappings::insert_sfs_mappings(&self.pool, mappings).await?)
    }
}
