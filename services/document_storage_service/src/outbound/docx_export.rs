//! DOCX export persistence using the primary database and immutable S3
//! objects, and the live export built from a document's collaborative room.

use std::io::{Cursor, Write};
use std::sync::Arc;
use std::time::Duration;

use documents_hex::domain::docx_export::{
    DocxExportStore, DocxLiveCopy, LiveBuild, UploadWithoutParts,
};
use documents_hex::domain::docx_live::room_docx;
use documents_hex::domain::ports::DocxLiveFlag;
use documents_hex::outbound::docx_live_flag::FlaggedDocxLive;
use feature_flags_outbound::posthog::PostHogFeatureFlags;
use model::document::BomPart;
use model_owner::Owner;
use s3_key::build_original_docx_key;
use s3_key::document_key_url_path;
use sha2::{Digest, Sha256};
use sync_service_client::document_state::DocumentStateError;
use tokio::sync::Semaphore;
use tracing::Instrument;

use crate::api::context::ApiContext;
use crate::service::cloudfront::{get_cloudfront_signed_options, get_presigned_url};
use crate::service::s3::S3;

#[derive(Debug, thiserror::Error)]
pub enum DocxExportError {
    #[error("unable to read or export document parts")]
    Storage(#[from] anyhow::Error),
}

/// The version's paths and content hashes identify both the stored archive and
/// the CDN URL. Old document-id-only exports may contain an empty ZIP.
fn export_key(document_id: &str, parts: &[BomPart]) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update((part.path.len() as u64).to_be_bytes());
        hash.update(part.path.as_bytes());
        hash.update((part.sha.len() as u64).to_be_bytes());
        hash.update(part.sha.as_bytes());
    }
    // Keep the two-segment temporary-file shape so storage event consumers
    // classify this as an export rather than a new document upload.
    format!("temp_files/{document_id}-{:x}.docx", hash.finalize())
}

#[tracing::instrument(skip_all, fields(document_id = %document_id, part_count = parts.len(), cache_hit), err)]
async fn store_export(
    s3: &S3,
    document_id: &str,
    mut parts: Vec<BomPart>,
) -> anyhow::Result<String> {
    parts.sort_by(|a, b| a.path.cmp(&b.path));
    let key = export_key(document_id, &parts);
    let exists = s3.exists(&key).await?;
    tracing::Span::current().record("cache_hit", exists);
    if !exists {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for part in parts {
            let content = s3.get_document(&part.sha).await?;
            zip.start_file::<_, ()>(part.path, zip::write::FileOptions::default())?;
            zip.write_all(&content)?;
        }
        s3.upload_document(&key, zip.finish()?.into_inner()).await?;
    }
    Ok(key)
}

/// Bumped whenever the engine saves the same state differently, so exports
/// made by an older engine are not served again.
const DOCX_EXPORT_REVISION: u32 = 1;

/// Live exports built at once by one task: each holds the room's state, the
/// engine's document and the file in memory.
const MAX_CONCURRENT_BUILDS: usize = 4;

/// How long an export waits for a build slot before the caller is told to
/// retry (`409` + `Retry-After`, which the web treats as processing).
const BUILD_WAIT: Duration = Duration::from_secs(20);

/// What a live export needs besides the request context: the rollout flag
/// and the build slots.
#[derive(Clone)]
pub struct DocxLiveExports {
    pub flag: Arc<FlaggedDocxLive<PostHogFeatureFlags>>,
    builds: Arc<Semaphore>,
}

impl DocxLiveExports {
    pub fn new(flags: PostHogFeatureFlags) -> Self {
        Self {
            flag: Arc::new(FlaggedDocxLive(flags)),
            builds: Arc::new(Semaphore::new(MAX_CONCURRENT_BUILDS)),
        }
    }
}

/// An export of one room version. The version and the engine revision
/// identify it, so a newer edit or engine never reuses it.
fn live_export_key(document_id: &str, version: &str) -> String {
    let mut hash = Sha256::new();
    hash.update((document_id.len() as u64).to_be_bytes());
    hash.update(document_id.as_bytes());
    hash.update((version.len() as u64).to_be_bytes());
    hash.update(version.as_bytes());
    hash.update(DOCX_EXPORT_REVISION.to_be_bytes());
    // The temporary-file shape of `export_key`: storage event consumers
    // classify it as an export, and the bucket expires it after a day.
    format!("temp_files/{document_id}-live-{:x}.docx", hash.finalize())
}

/// The key of the document's kept original upload, when there is one.
#[tracing::instrument(skip_all, fields(document_id = %document_id, kept), err)]
async fn kept_original_key(
    s3: &S3,
    owner: &Owner,
    document_id: &str,
) -> anyhow::Result<Option<String>> {
    let key = build_original_docx_key(owner, document_id);
    let kept = s3.exists(&key).await?;
    tracing::Span::current().record("kept", kept);
    Ok(kept.then_some(key))
}

fn sign_document_key(ctx: &ApiContext, key: &str) -> anyhow::Result<String> {
    let signed_options = get_cloudfront_signed_options(
        &ctx.config
            .document_storage_service_cloudfront_signer_public_key_id,
        ctx.config
            .document_storage_service_cloudfront_signer_private_key
            .as_ref(),
        ctx.config
            .document_storage_service_presigned_url_expiry_seconds,
    )?;
    get_presigned_url(
        &ctx.config
            .document_storage_service_cloudfront_distribution_url,
        &document_key_url_path(key),
        &signed_options,
    )
}

impl DocxExportStore for ApiContext {
    type Err = DocxExportError;

    #[tracing::instrument(skip_all, fields(document_id = %document_id), err)]
    async fn parts(&self, document_id: &str) -> Result<Vec<BomPart>, Self::Err> {
        Ok(macro_db_client::document::get_document_bom(self.db.clone(), document_id).await?)
    }

    #[tracing::instrument(skip_all, fields(document_id = %document_id), err)]
    async fn export_parts(
        &self,
        document_id: &str,
        parts: Vec<BomPart>,
    ) -> Result<String, Self::Err> {
        let key = store_export(&self.s3_client, document_id, parts).await?;
        Ok(sign_document_key(self, &key)?)
    }

    async fn without_parts(&self, document_id: &str) -> Result<UploadWithoutParts, Self::Err> {
        let document = macro_db_client::document::get_basic_document(&self.db, document_id)
            .await
            .map_err(anyhow::Error::from)?;
        if let Some(key) = kept_original_key(&self.s3_client, &document.owner, document_id).await? {
            return Ok(UploadWithoutParts::KeptOriginal(sign_document_key(
                self, &key,
            )?));
        }
        let created_at = sqlx::query_scalar!(
            r#"SELECT "createdAt" FROM "Document" WHERE id = $1"#,
            document_id,
        )
        .fetch_one(&self.db)
        .await
        .map_err(anyhow::Error::from)?;
        Ok(UploadWithoutParts::NotKept {
            created_at: created_at.and_utc(),
        })
    }
}

impl DocxLiveCopy for ApiContext {
    type Err = DocxExportError;

    #[tracing::instrument(skip_all, fields(document_id = %document_id, enabled))]
    async fn enabled(&self, document_id: &str) -> bool {
        let enabled = match macro_db_client::document::get_basic_document(&self.db, document_id)
            .await
        {
            Ok(document) => self.docx_live.flag.enabled(&document.owner).await,
            Err(error) => {
                tracing::warn!(error = ?error, "live DOCX export owner unreadable; exporting the upload");
                false
            }
        };
        tracing::Span::current().record("enabled", enabled);
        enabled
    }

    #[tracing::instrument(name = "sync.version", skip_all, fields(document_id = %document_id), err)]
    async fn version(&self, document_id: &str) -> Result<Option<String>, Self::Err> {
        Ok(self
            .sync_service_client
            .version(document_id)
            .await
            .map_err(anyhow::Error::new)?)
    }

    #[tracing::instrument(skip_all, fields(document_id = %document_id, version = %version), err)]
    async fn cached(&self, document_id: &str, version: &str) -> Result<Option<String>, Self::Err> {
        let key = live_export_key(document_id, version);
        if !self.s3_client.exists(&key).await? {
            return Ok(None);
        }
        Ok(Some(sign_document_key(self, &key)?))
    }

    #[tracing::instrument(
        skip_all,
        fields(document_id = %document_id, state_bytes, export_bytes, build_ms, version),
        err
    )]
    async fn build(&self, document_id: &str) -> Result<LiveBuild, Self::Err> {
        // The slot is held until the build itself ends: a caller that gives
        // up (and retries) must not free it while the build still runs.
        let Ok(permit) =
            tokio::time::timeout(BUILD_WAIT, self.docx_live.builds.clone().acquire_owned()).await
        else {
            tracing::warn!("live DOCX export waited too long for a build slot");
            return Ok(LiveBuild::Busy);
        };
        let permit = permit.map_err(anyhow::Error::new)?;

        let state = match self
            .sync_service_client
            .current_state(document_id)
            .instrument(tracing::info_span!("sync.current_state"))
            .await
        {
            Ok(Some(state)) => state,
            Ok(None) => return Ok(LiveBuild::Unseeded),
            Err(DocumentStateError::TooLarge) => return Ok(LiveBuild::TooLarge),
            Err(error) => return Err(anyhow::Error::new(error).into()),
        };
        let span = tracing::Span::current();
        span.record("state_bytes", state.snapshot.len());

        let build_span = tracing::info_span!(parent: &span, "docx.build");
        let started = std::time::Instant::now();
        let snapshot = state.snapshot;
        let built = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            build_span.in_scope(|| room_docx(&snapshot))
        })
        .await
        .map_err(anyhow::Error::new)??;
        let Some(built) = built else {
            return Ok(LiveBuild::Unseeded);
        };
        // Stored under the version as sync-service names it, the name
        // `cached` looks up; the version read from the snapshot only stands
        // in for a sync-service that predates the header.
        let version = state.version.unwrap_or(built.version);
        span.record("build_ms", started.elapsed().as_millis() as u64);
        span.record("export_bytes", built.docx.len());
        span.record("version", version.as_str());

        let key = live_export_key(document_id, &version);
        self.s3_client
            .upload_document(&key, built.docx)
            .instrument(tracing::info_span!("export.store"))
            .await?;
        Ok(LiveBuild::Ready(sign_document_key(self, &key)?))
    }
}

#[cfg(test)]
mod test;
