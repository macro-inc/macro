//! Strictly read-only [`LegacyArchiveStorePort`] adapter reading immutable v0 S3 archives
//! and legacy Word BOM part sets.

use std::collections::HashSet;
use std::io::{Cursor, Write as _};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use documents_core::content::{DocumentContentLocation, DocumentContentState};
use futures::{StreamExt, TryStreamExt};
use office_runtime_core::{
    LegacyArchiveBytes, LegacyArchiveStorePort, OfficeDocumentRecord, OfficeFormat,
    OfficeRuntimeError,
};
use s3_key::{build_cloud_storage_bucket_document_key, build_original_docx_key};
use shared_types::document::BomPart;
use sqlx::PgPool;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// Maximum number of Word BOM part objects downloaded concurrently from S3.
pub const PART_DOWNLOADS: usize = 8;

/// Default maximum legacy v0 Office archive size accepted in bytes (256 MiB).
pub const DEFAULT_MAX_LEGACY_ARCHIVE_BYTES: usize = 256 * 1024 * 1024;

/// Initial per-object buffer preallocation cap so an inflated `Content-Length` header cannot
/// force a large allocation before body bytes actually arrive.
const INITIAL_OBJECT_BUFFER_CAP: usize = 64 * 1024;

/// Shared lock-free aggregate byte budget enforced across concurrent BOM part downloads.
#[derive(Clone, Debug)]
struct ByteBudget {
    remaining: Arc<AtomicUsize>,
}

impl ByteBudget {
    fn new(limit: usize) -> Self {
        Self {
            remaining: Arc::new(AtomicUsize::new(limit)),
        }
    }

    fn reserve(&self, amount: usize) -> Result<(), OfficeRuntimeError> {
        loop {
            let avail = self.remaining.load(Ordering::Acquire);
            let next = avail
                .checked_sub(amount)
                .ok_or(OfficeRuntimeError::RoomStateTooLarge)?;
            if self
                .remaining
                .compare_exchange_weak(avail, next, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                return Ok(());
            }
        }
    }

    fn release(&self, amount: usize) {
        if amount > 0 {
            self.remaining.fetch_add(amount, Ordering::Release);
        }
    }
}

/// RAII byte reservation against a shared [`ByteBudget`]: releases reserved bytes on error or
/// cancellation, and trims any over-reported `Content-Length` surplus on [`Self::commit`].
struct BudgetGuard<'a> {
    budget: &'a ByteBudget,
    reserved: usize,
    used: usize,
    committed: bool,
}

impl<'a> BudgetGuard<'a> {
    fn new(budget: &'a ByteBudget) -> Self {
        Self {
            budget,
            reserved: 0,
            used: 0,
            committed: false,
        }
    }

    fn reserve_upfront(&mut self, declared_len: usize) -> Result<(), OfficeRuntimeError> {
        self.budget.reserve(declared_len)?;
        self.reserved = self.reserved.saturating_add(declared_len);
        Ok(())
    }

    fn consume_chunk(&mut self, chunk_len: usize) -> Result<(), OfficeRuntimeError> {
        let new_used = self
            .used
            .checked_add(chunk_len)
            .ok_or(OfficeRuntimeError::RoomStateTooLarge)?;
        if new_used > self.reserved {
            let extra = new_used - self.reserved;
            self.budget.reserve(extra)?;
            self.reserved = new_used;
        }
        self.used = new_used;
        Ok(())
    }

    fn commit(mut self) {
        let surplus = self.reserved.saturating_sub(self.used);
        self.budget.release(surplus);
        self.committed = true;
    }
}

impl Drop for BudgetGuard<'_> {
    fn drop(&mut self) {
        if !self.committed {
            self.budget.release(self.reserved);
        }
    }
}

/// Strictly read-only legacy v0 archive reader backed by Postgres metadata and S3 `GetObject`.
///
/// This adapter exposes no S3 write or delete operations so original v0 archives remain
/// immutable during and after lazy upgrade to `SyncService`.
#[derive(Clone)]
pub struct S3LegacyOfficeArchive {
    db: PgPool,
    s3: aws_sdk_s3::Client,
    bucket: String,
    max_archive_bytes: usize,
}

impl S3LegacyOfficeArchive {
    /// Constructs a read-only legacy archive store with [`DEFAULT_MAX_LEGACY_ARCHIVE_BYTES`].
    pub fn new(db: PgPool, s3: aws_sdk_s3::Client, bucket: impl Into<String>) -> Self {
        Self {
            db,
            s3,
            bucket: bucket.into(),
            max_archive_bytes: DEFAULT_MAX_LEGACY_ARCHIVE_BYTES,
        }
    }

    /// Overrides the maximum legacy archive byte bound enforced while reading from S3.
    pub fn with_max_archive_bytes(mut self, max_archive_bytes: usize) -> Self {
        self.max_archive_bytes = max_archive_bytes;
        self
    }

    /// Returns the configured maximum archive byte bound.
    pub fn max_archive_bytes(&self) -> usize {
        self.max_archive_bytes
    }

    async fn read_object_bounded(
        &self,
        key: &str,
        max_bytes: usize,
    ) -> Result<Option<Vec<u8>>, OfficeRuntimeError> {
        let budget = ByteBudget::new(max_bytes);
        self.read_object_with_budget(key, max_bytes, &budget).await
    }

    async fn read_object_with_budget(
        &self,
        key: &str,
        max_bytes: usize,
        budget: &ByteBudget,
    ) -> Result<Option<Vec<u8>>, OfficeRuntimeError> {
        let mut response = match self
            .s3
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
        {
            Ok(response) => response,
            Err(err) if is_no_such_key_error(&err) => return Ok(None),
            Err(err) => {
                return Err(OfficeRuntimeError::Backend(format!(
                    "failed to read legacy S3 object: {err}"
                )));
            }
        };

        let mut guard = BudgetGuard::new(budget);
        let declared_len = match response.content_length() {
            Some(len) if len > 0 => {
                let len_usize =
                    usize::try_from(len).map_err(|_| OfficeRuntimeError::RoomStateTooLarge)?;
                if len_usize > max_bytes {
                    return Err(OfficeRuntimeError::RoomStateTooLarge);
                }
                guard.reserve_upfront(len_usize)?;
                len_usize
            }
            _ => 0,
        };

        let mut bytes = Vec::with_capacity(declared_len.min(INITIAL_OBJECT_BUFFER_CAP));

        while let Some(chunk) = response.body.try_next().await.map_err(|err| {
            OfficeRuntimeError::Backend(format!("failed streaming legacy S3 object: {err}"))
        })? {
            if bytes.len().saturating_add(chunk.len()) > max_bytes {
                return Err(OfficeRuntimeError::RoomStateTooLarge);
            }
            guard.consume_chunk(chunk.len())?;
            bytes.extend_from_slice(&chunk);
        }

        guard.commit();
        Ok(Some(bytes))
    }

    async fn download_bom_parts(
        &self,
        mut parts: Vec<BomPart>,
    ) -> Result<LegacyArchiveBytes, OfficeRuntimeError> {
        parts.sort_by(|a, b| a.path.cmp(&b.path));
        let max_bytes = self.max_archive_bytes;
        let budget = ByteBudget::new(max_bytes);
        let part_count = parts.len();

        let mut stream = futures::stream::iter(parts)
            .map(|part| {
                let budget = budget.clone();
                async move {
                    let bytes = self
                        .read_object_with_budget(&part.sha, max_bytes, &budget)
                        .await?;
                    Ok::<_, OfficeRuntimeError>((part.path, bytes))
                }
            })
            .buffered(PART_DOWNLOADS);

        let mut assembled_inputs = Vec::with_capacity(part_count);
        while let Some((path, maybe_bytes)) = stream.try_next().await? {
            let Some(bytes) = maybe_bytes else {
                return Ok(LegacyArchiveBytes::Missing);
            };
            assembled_inputs.push((path, bytes));
        }

        let zip_bytes = assemble_bom_zip(&assembled_inputs, max_bytes)?;
        Ok(LegacyArchiveBytes::Ready(zip_bytes))
    }

    async fn read_versioned_object(
        &self,
        record: &OfficeDocumentRecord,
    ) -> Result<LegacyArchiveBytes, OfficeRuntimeError> {
        let (version_id, uploaded) =
            match macro_db_client::document::get_latest_document_version_id(
                &self.db,
                &record.document_id,
            )
            .await
            {
                Ok(version) => version,
                Err(err) if is_row_not_found(&err) => {
                    return Ok(if record.content.state == DocumentContentState::Pending {
                        LegacyArchiveBytes::Pending
                    } else {
                        LegacyArchiveBytes::Missing
                    });
                }
                Err(err) => {
                    return Err(OfficeRuntimeError::Backend(format!(
                        "failed to look up latest document version: {err}"
                    )));
                }
            };

        let key =
            build_cloud_storage_bucket_document_key(&record.owner, &record.document_id, version_id);
        match self
            .read_object_bounded(&key, self.max_archive_bytes)
            .await?
        {
            Some(bytes) => Ok(LegacyArchiveBytes::Ready(bytes)),
            None if !uploaded || record.content.state == DocumentContentState::Pending => {
                Ok(LegacyArchiveBytes::Pending)
            }
            None => Ok(LegacyArchiveBytes::Missing),
        }
    }

    async fn read_docx_bom_archive(
        &self,
        record: &OfficeDocumentRecord,
    ) -> Result<LegacyArchiveBytes, OfficeRuntimeError> {
        let parts =
            match macro_db_client::document::get_document_bom(self.db.clone(), &record.document_id)
                .await
            {
                Ok(parts) => parts,
                Err(err) if is_row_not_found(&err) => {
                    let original_key = build_original_docx_key(&record.owner, &record.document_id);
                    if let Some(bytes) = self
                        .read_object_bounded(&original_key, self.max_archive_bytes)
                        .await?
                    {
                        return Ok(LegacyArchiveBytes::Ready(bytes));
                    }
                    return self.read_versioned_object(record).await;
                }
                Err(err) => {
                    return Err(OfficeRuntimeError::Backend(format!(
                        "failed to load Word document BOM parts: {err}"
                    )));
                }
            };

        if parts.is_empty() {
            let original_key = build_original_docx_key(&record.owner, &record.document_id);
            if let Some(bytes) = self
                .read_object_bounded(&original_key, self.max_archive_bytes)
                .await?
            {
                return Ok(LegacyArchiveBytes::Ready(bytes));
            }
            if record.content.state == DocumentContentState::Pending {
                return Ok(LegacyArchiveBytes::Pending);
            }
            return self.read_versioned_object(record).await;
        }

        self.download_bom_parts(parts).await
    }
}

impl LegacyArchiveStorePort for S3LegacyOfficeArchive {
    #[tracing::instrument(
        name = "office_runtime.legacy.read_archive",
        skip_all,
        fields(document_id = %record.document_id, format = %format)
    )]
    async fn read_legacy_archive(
        &self,
        record: &OfficeDocumentRecord,
        format: OfficeFormat,
    ) -> Result<LegacyArchiveBytes, OfficeRuntimeError> {
        if record.content.state == DocumentContentState::Failed {
            return Err(OfficeRuntimeError::LegacyArchiveFailed(
                record.content.failure,
            ));
        }

        let result = match (format, record.content.location) {
            (OfficeFormat::Word, Some(DocumentContentLocation::ObjectStorage)) => {
                self.read_versioned_object(record).await
            }
            (OfficeFormat::Word, _) => self.read_docx_bom_archive(record).await,
            _ => self.read_versioned_object(record).await,
        };

        result.inspect_err(|err| {
            tracing::error!(
                error_kind = err.kind_str(),
                "failed to read immutable v0 legacy office archive"
            );
        })
    }
}

/// Assembles sorted legacy Word BOM `(path, bytes)` parts into a valid ZIP archive while
/// enforcing `max_total_bytes` and rejecting empty or path-traversal entry names.
pub fn assemble_bom_zip(
    parts: &[(String, Vec<u8>)],
    max_total_bytes: usize,
) -> Result<Vec<u8>, OfficeRuntimeError> {
    if parts.is_empty() {
        return Err(OfficeRuntimeError::LegacyArchiveMissing);
    }

    let mut total_bytes: usize = 0;
    let mut seen_names: HashSet<String> = HashSet::with_capacity(parts.len());
    let mut normalized_parts: Vec<(&str, &[u8])> = Vec::with_capacity(parts.len());
    for (path, data) in parts {
        let entry_name = normalize_zip_entry_name(path)?;
        if !seen_names.insert(entry_name.to_ascii_lowercase()) {
            return Err(OfficeRuntimeError::InvalidRoomState(
                "duplicate or case-colliding BOM part path in legacy archive".to_owned(),
            ));
        }
        total_bytes = total_bytes.saturating_add(data.len());
        if total_bytes > max_total_bytes {
            return Err(OfficeRuntimeError::RoomStateTooLarge);
        }
        normalized_parts.push((entry_name, data.as_slice()));
    }
    normalized_parts.sort_by(|(a, _), (b, _)| a.cmp(b));

    let mut cursor = Cursor::new(Vec::with_capacity(total_bytes));
    {
        let mut writer = ZipWriter::new(&mut cursor);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (entry_name, data) in normalized_parts {
            writer.start_file(entry_name, options).map_err(|err| {
                OfficeRuntimeError::Backend(format!("failed starting BOM zip entry: {err}"))
            })?;
            writer.write_all(data).map_err(|err| {
                OfficeRuntimeError::Backend(format!("failed writing BOM zip entry: {err}"))
            })?;
        }
        writer.finish().map_err(|err| {
            OfficeRuntimeError::Backend(format!("failed finalizing BOM zip archive: {err}"))
        })?;
    }

    Ok(cursor.into_inner())
}

fn normalize_zip_entry_name(raw: &str) -> Result<&str, OfficeRuntimeError> {
    let trimmed = raw.trim_start_matches('/');
    if trimmed.is_empty() || trimmed.contains('\\') || trimmed.contains('\0') {
        return Err(OfficeRuntimeError::InvalidRoomState(
            "invalid BOM part path in legacy archive".to_owned(),
        ));
    }
    if trimmed
        .split('/')
        .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err(OfficeRuntimeError::InvalidRoomState(
            "path traversal segment in legacy BOM part path".to_owned(),
        ));
    }
    Ok(trimmed)
}

fn is_no_such_key_error(
    error: &aws_sdk_s3::error::SdkError<aws_sdk_s3::operation::get_object::GetObjectError>,
) -> bool {
    error
        .as_service_error()
        .is_some_and(|service_err| service_err.is_no_such_key())
}

fn is_row_not_found(err: &anyhow::Error) -> bool {
    err.chain().any(|cause| {
        cause
            .downcast_ref::<sqlx::Error>()
            .is_some_and(|sqlx_err| matches!(sqlx_err, sqlx::Error::RowNotFound))
    })
}

#[cfg(test)]
mod test;
