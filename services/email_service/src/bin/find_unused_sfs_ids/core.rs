mod target;
#[cfg(test)]
mod test;

use std::collections::{BTreeSet, HashSet};
use std::future::Future;
use std::path::PathBuf;

use macro_env::Environment;
use regex::Regex;
use rootcause::{Report, report};
use serde::{Serialize, Serializer};
use uuid::Uuid;

pub(crate) use target::{
    ConfigError, ExtractionConcurrency, SslMode, TargetRefusal, ValidatedPostgresTarget,
    parse_postgres_url, resolve_all_mappings_file, resolve_extraction_concurrency,
    resolve_unused_uuids_file, resolve_used_uuids_file, validate_ambient_environment,
    validate_distinct_paths, validate_process_overrides,
};
#[cfg(test)]
pub(crate) use target::{same_environment, validate_file_path};

/// Process-level outcome mapped exhaustively to an exit status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    OperationalFailure,
    Refused,
}

/// Narrow read-only database port for loading SFS mapping destination URLs.
pub(crate) trait MappingCatalogStore: Send + Sync {
    fn fetch_all_mapping_destinations(
        &self,
    ) -> impl Future<Output = Result<Vec<String>, Report>> + Send;
}

/// Narrow artifact filesystem port for used UUIDs, cached mappings, and unused UUID output.
pub(crate) trait UnusedArtifactStore: Send + Sync {
    fn load_used_uuids(&self) -> impl Future<Output = Result<HashSet<Uuid>, Report>> + Send;

    fn load_cached_mapping_uuids(
        &self,
    ) -> impl Future<Output = Result<Option<BTreeSet<Uuid>>, Report>> + Send;

    fn save_mapping_uuids(&self, uuids: &[Uuid])
    -> impl Future<Output = Result<(), Report>> + Send;

    fn write_unused_uuids(
        &self,
        uuids: &[Uuid],
        overwrite: bool,
    ) -> impl Future<Output = Result<(), Report>> + Send;
}

/// Compiled extractor for SFS UUIDs in `email_sfs_mappings.destination` URLs.
#[derive(Debug)]
pub(crate) struct MappingUuidExtractor {
    regex: Regex,
}

impl MappingUuidExtractor {
    /// Compile the destination URL UUID pattern once without panicking.
    pub(crate) fn new() -> Result<Self, Report> {
        // Match an HTTP(S) URL whose final path segment is a canonical hyphenated UUID,
        // optionally followed by a query string or fragment.
        let regex = Regex::new(
            r#"(?i)^https?://[^\s"'<>]+/([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})(?:[?#].*)?$"#,
        )
        .map_err(|_| report!("failed to compile mapping destination UUID pattern"))?;

        Ok(Self { regex })
    }

    /// Extract and validate a single SFS UUID from a mapping destination URL.
    pub(crate) fn extract(&self, destination: &str) -> Result<Uuid, Report> {
        let captures = self
            .regex
            .captures(destination)
            .ok_or_else(|| report!("mapping destination URL does not end with a valid SFS UUID"))?;
        let raw_uuid = captures
            .get(1)
            .ok_or_else(|| report!("mapping destination URL is missing UUID capture"))?;
        Uuid::parse_str(raw_uuid.as_str())
            .map_err(|_| report!("mapping destination URL contains an invalid UUID"))
    }

    /// Extract and deduplicate SFS UUIDs from all destination rows in deterministic sorted order.
    pub(crate) fn extract_all(&self, destinations: &[String]) -> Result<BTreeSet<Uuid>, Report> {
        let mut uuids = BTreeSet::new();
        for (index, destination) in destinations.iter().enumerate() {
            let row_number = index + 1;
            let uuid = self.extract(destination).map_err(|_| {
                report!("mapping destination row {row_number} does not contain a valid SFS UUID")
            })?;
            uuids.insert(uuid);
        }

        Ok(uuids)
    }
}

/// Compute `all_mapping_uuids - used_uuids` in deterministic sorted order.
pub(crate) fn compute_unused_uuids(
    all_mapping_uuids: &BTreeSet<Uuid>,
    used_uuids: &HashSet<Uuid>,
) -> Vec<Uuid> {
    all_mapping_uuids
        .iter()
        .copied()
        .filter(|uuid| !used_uuids.contains(uuid))
        .collect()
}

/// Validated run parameters passed into the unused-UUID workflow.
#[derive(Clone, Debug)]
pub(crate) struct FindUnusedSfsRequest {
    pub(crate) environment: Environment,
    pub(crate) database: Option<String>,
    pub(crate) used_uuids_file: PathBuf,
    pub(crate) all_mappings_file: PathBuf,
    pub(crate) unused_uuids_file: PathBuf,
    pub(crate) extraction_concurrency: ExtractionConcurrency,
    pub(crate) overwrite: bool,
    pub(crate) replacing_existing_output: bool,
}

/// Structured report written to stdout (human text or single-line JSON).
#[derive(Clone, Debug, Serialize)]
pub(crate) struct FindUnusedSfsReport {
    #[serde(serialize_with = "serialize_environment")]
    pub(crate) environment: Environment,
    pub(crate) database: Option<String>,
    pub(crate) used_uuids_file: String,
    pub(crate) all_mappings_file: String,
    pub(crate) unused_uuids_file: String,
    pub(crate) extraction_concurrency: usize,
    pub(crate) overwrite: bool,
    pub(crate) cache_reused: bool,
    pub(crate) total_used_uuids: usize,
    pub(crate) total_mapping_uuids: usize,
    pub(crate) unused_uuids: usize,
    pub(crate) unused_percentage: Option<f64>,
}

fn serialize_environment<S: Serializer>(
    environment: &Environment,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&environment.to_string())
}

/// Load used UUIDs, reuse or fetch all mapping UUIDs, compute the deterministic
/// set difference (`all_mappings - used_uuids`), and persist unused UUIDs.
pub(crate) async fn run_find_unused_sfs<C, A>(
    catalog_store: &C,
    artifact_store: &A,
    request: FindUnusedSfsRequest,
) -> Result<FindUnusedSfsReport, Report>
where
    C: MappingCatalogStore,
    A: UnusedArtifactStore,
{
    let extractor = MappingUuidExtractor::new()?;

    let used_uuids = artifact_store.load_used_uuids().await?;
    let total_used_uuids = used_uuids.len();
    tracing::info!(total_used_uuids, "loaded used SFS UUIDs from file");

    let (all_mapping_uuids, cache_reused) = match artifact_store.load_cached_mapping_uuids().await?
    {
        Some(cached_uuids) => {
            tracing::info!(
                total_mapping_uuids = cached_uuids.len(),
                "reusing cached SFS mapping UUIDs from file"
            );
            (cached_uuids, true)
        }
        None => {
            let destinations = catalog_store.fetch_all_mapping_destinations().await?;
            tracing::info!(
                rows = destinations.len(),
                "fetched SFS mapping destinations from PostgreSQL"
            );
            let extracted = extractor.extract_all(&destinations)?;
            let sorted_mappings: Vec<Uuid> = extracted.iter().copied().collect();
            artifact_store.save_mapping_uuids(&sorted_mappings).await?;
            tracing::info!(
                total_mapping_uuids = sorted_mappings.len(),
                "cached extracted SFS mapping UUIDs to file"
            );
            (extracted, false)
        }
    };

    let total_mapping_uuids = all_mapping_uuids.len();
    let unused = compute_unused_uuids(&all_mapping_uuids, &used_uuids);
    let unused_count = unused.len();

    artifact_store
        .write_unused_uuids(&unused, request.overwrite)
        .await?;

    let unused_percentage = if total_mapping_uuids > 0 {
        Some((unused_count as f64 / total_mapping_uuids as f64) * 100.0)
    } else {
        None
    };

    Ok(FindUnusedSfsReport {
        environment: request.environment,
        database: request.database,
        used_uuids_file: request.used_uuids_file.display().to_string(),
        all_mappings_file: request.all_mappings_file.display().to_string(),
        unused_uuids_file: request.unused_uuids_file.display().to_string(),
        extraction_concurrency: request.extraction_concurrency.get(),
        overwrite: request.overwrite,
        cache_reused,
        total_used_uuids,
        total_mapping_uuids,
        unused_uuids: unused_count,
        unused_percentage,
    })
}
