//! Which static-file URL an image the email service rehosted now lives at,
//! keyed by where it came from, so each source is uploaded once.
#![deny(missing_docs)]

use std::collections::{HashMap, HashSet};
use std::future::Future;

/// Reads and records source to static-file URL mappings.
pub trait SfsMappingStore: Send + Sync {
    /// Why a read or write failed.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Where `source` was rehosted, if it was.
    fn fetch_sfs_mapping(
        &self,
        source: &str,
    ) -> impl Future<Output = Result<Option<String>, Self::Err>> + Send;

    /// Where each of `sources` that was rehosted lives, keyed by source.
    fn fetch_sfs_mappings(
        &self,
        sources: &HashSet<String>,
    ) -> impl Future<Output = Result<HashMap<String, String>, Self::Err>> + Send;

    /// Records each source to destination mapping, keeping the first
    /// destination stored for a source. Sources too long to index are
    /// skipped. Returns how many mappings were new.
    fn insert_sfs_mappings(
        &self,
        mappings: &HashMap<String, String>,
    ) -> impl Future<Output = Result<u64, Self::Err>> + Send;
}
