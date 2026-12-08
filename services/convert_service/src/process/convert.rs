use nix::{
    libc::_exit,
    unistd::{ForkResult, fork},
};
use rs_libreoffice_bindings::Office;
use std::{
    borrow::Cow,
    fs::File,
    io::Write,
    path::Path,
    time::{Duration, Instant},
};

use anyhow::Context;
use shared_types::convert::ConvertQueueMessage;
use tracing::Instrument;

use crate::{
    config::{LOK_PATH, WEB_SOCKET_RESPONSE_LAMBDA},
    model::{BomPart, DocxUploadJobData, DocxUploadJobResult, DocxUploadJobSuccessDataInner},
    process::wait_sites,
    utils::{
        cleanup_folder, conversion_timeout, get_lok_filter_from_file_types, resolve_file_type,
    },
};

/// The LibreOffice user profile of one conversion, inside its job folder.
const LOK_PROFILE_DIR: &str = "lok-profile";

/// Zero-byte marker written inside the job folder once LibreOfficeKit finishes
/// initializing in the child. If the child crashes or times out before this
/// file exists, the failure happened during LOK startup rather than while
/// converting the document.
const LOK_READY_MARKER: &str = "lok-ready";

/// Minimum free space required on the job folder's filesystem to treat a
/// failed LibreOffice load or save as a document failure rather than a full
/// task disk.
pub(super) const MIN_FREE_DISK_BYTES_FOR_DAMAGED: u64 = 64 * 1024 * 1024;

/// LibreOfficeKit load options for every conversion. `Batch=true` cancels
/// every dialog LibreOffice opens in the child from then on, which nothing
/// there can answer: a damaged package otherwise waits on "repair this file?"
/// until the conversion times out.
const LOK_LOAD_OPTIONS: &str = "Batch=true";

/// The convert queue's `maxReceiveCount` (`infra/stacks/convert-service/index.ts`).
/// A conversion failure on this receive moves the message to the dead-letter
/// queue next, so pending Word uploads are marked `damaged`.
pub(crate) const CONVERT_MAX_RECEIVES: u32 = 2;

/// Child exit status when LibreOffice failed to load or save the document.
pub(super) const EXIT_CONVERSION_FAILED: i32 = 1;

/// Child exit status when LibreOfficeKit failed to initialize before opening
/// the document (for example a broken install or a full task disk).
pub(super) const EXIT_LOK_INIT_FAILED: i32 = 2;

/// Child exit status when LibreOffice failed to load or save while the task
/// disk had fewer than [`MIN_FREE_DISK_BYTES_FOR_DAMAGED`] free bytes or could
/// not be measured via `statvfs`. Recorded in the child at failure time so
/// space freed on `_exit` or by a sibling job cannot erase the host-side
/// disk-pressure evidence before the parent runs `statvfs`.
pub(super) const EXIT_LOW_DISK_SPACE: i32 = 3;

/// Why a conversion attempt failed.
///
/// Only `ConversionFailed` can mark a document `damaged` on the final queue
/// receive; timeouts, S3, disk, LOK-init, OOM/stop-signal, and message errors
/// leave the document `pending` (with Download, Try again, and backfill
/// eligibility intact).
#[derive(Debug)]
pub(crate) enum ConvertError {
    /// After LibreOfficeKit initialized (with disk space available and without
    /// timing out), the child exited with [`EXIT_CONVERSION_FAILED`] or crashed
    /// with a signal while converting the document.
    ConversionFailed(anyhow::Error),
    /// Anything that does not establish the document itself is damaged: bad
    /// message or unsupported file types, S3 I/O, local filesystem/fork/wait
    /// errors, LibreOfficeKit init failure (exit, crash, or timeout before
    /// loading the document), full task disk, conversion timeout, or a child
    /// stopped by SIGTERM/SIGINT or an external SIGKILL (such as the OOM
    /// killer).
    Other(anyhow::Error),
}

impl ConvertError {
    pub(super) fn is_conversion_failure(&self) -> bool {
        matches!(self, Self::ConversionFailed(_))
    }

    pub(super) fn into_anyhow(self) -> anyhow::Error {
        match self {
            Self::ConversionFailed(err) | Self::Other(err) => err,
        }
    }
}

impl std::fmt::Display for ConvertError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ConversionFailed(err) | Self::Other(err) => std::fmt::Display::fmt(err, f),
        }
    }
}

impl std::error::Error for ConvertError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::ConversionFailed(err) | Self::Other(err) => err.source(),
        }
    }
}

/// Marks a pending Word document as permanently damaged after its final
/// conversion failure.
pub(crate) trait FailedDocumentStore: Send + Sync {
    fn mark_pending_docx_damaged(
        &self,
        document_id: &str,
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;
}

impl FailedDocumentStore for sqlx::PgPool {
    async fn mark_pending_docx_damaged(&self, document_id: &str) -> anyhow::Result<bool> {
        crate::docx_files::mark_pending_docx_damaged(self, document_id).await
    }
}

pub(super) fn is_docx_key(key: &str) -> bool {
    key.to_ascii_lowercase().ends_with(".docx")
}

/// Whether this SQS delivery is the last before the convert queue moves the
/// message to its dead-letter queue.
pub(super) fn is_last_receive(receive_count: Option<u32>) -> bool {
    receive_count.is_some_and(|count| count >= CONVERT_MAX_RECEIVES)
}

/// The Word document id a conversion queue message belongs to when its failure
/// leaves a `.docx` upload stuck in `pending`.
///
/// Matches:
/// - DOCX → PDF (`{owner}/{document_id}/converted.pdf`), whether queued from
///   an upload, a renamed `.doc` upgrade's second pass, or the backfill's
///   `temp_files/{document_id}.docx` input;
/// - a legacy `.doc` uploaded as `.docx` upgrading beside itself in the
///   staging bucket (`{owner}/{document_id}/{bom_id}.upgraded[.{trace_id}].docx`).
///
/// Excludes legacy Office upgrades (`{owner}/{document_id}/upgraded.{docx|pptx|xlsx}`),
/// which stay `ready` as their legacy type, and unrelated keys.
pub(super) fn word_document_id_for_failure(req: &ConvertQueueMessage) -> Option<String> {
    if let Ok(key) = s3_key::DocumentKey::from_s3_key(&req.to_key) {
        return match key {
            s3_key::DocumentKey::ConvertedPdf {
                owner_segment,
                document_id,
            } if !owner_segment.is_empty() && !document_id.is_empty() => Some(document_id),
            _ => None,
        };
    }

    parse_upgraded_docx_staging_document_id(&req.to_key)
}

fn parse_upgraded_docx_staging_document_id(key: &str) -> Option<String> {
    let mut segments = key.split('/');
    let owner = segments.next()?;
    let document_id = segments.next()?;
    let file_name = segments.next()?;
    if segments.next().is_some() || owner.is_empty() || document_id.is_empty() {
        return None;
    }

    let mut parts = file_name.split('.');
    parts.next()?.parse::<i64>().ok()?;
    if parts.next()? != s3_key::UPGRADED_DOCUMENT_FILE_NAME {
        return None;
    }

    match (parts.next(), parts.next(), parts.next()) {
        (Some(ext), None, None) if ext.eq_ignore_ascii_case(s3_key::DOCX_EXTENSION) => {
            Some(document_id.to_string())
        }
        (Some(trace_id), Some(ext), None)
            if !trace_id.is_empty() && ext.eq_ignore_ascii_case(s3_key::DOCX_EXTENSION) =>
        {
            Some(document_id.to_string())
        }
        _ => None,
    }
}

fn document_id_for_span(req: &ConvertQueueMessage) -> Option<String> {
    if let Some(id) = word_document_id_for_failure(req) {
        return Some(id);
    }
    s3_key::DocumentKey::from_s3_key(&req.to_key)
        .ok()
        .and_then(|key| key.document_id().map(str::to_owned))
        .filter(|id| !id.is_empty())
}

/// Processes a message from the convert queue
/// Returns the job id and the convert queue message
///
/// The span is errored by the returned error. Cleaning up a folder that was
/// never created does not error it, so a job that failed before creating its
/// folder still shows that failure; any other cleanup failure logs an error
/// and errors the span.
pub async fn process_message(
    worker: &sqs_worker::SQSWorker,
    s3_client: &s3_client::S3,
    lambda_client: &lambda_client::Lambda,
    failed_documents: &impl FailedDocumentStore,
    message: &aws_sdk_sqs::types::Message,
) -> anyhow::Result<()> {
    process_message_with(
        worker,
        failed_documents,
        message,
        async |job_id, req| convert(job_id, req, s3_client).await,
        async |update| {
            lambda_client
                .invoke_event(&WEB_SOCKET_RESPONSE_LAMBDA, &update)
                .await
        },
    )
    .await
}

#[tracing::instrument(
    name = "process_message",
    err(Debug),
    skip(worker, failed_documents, message, run_conversion, send_job_update),
    fields(
        message_id = message.message_id,
        receive_count = sqs_worker::receive_count(message).map(i64::from),
        queue_wait_ms = sqs_worker::queue_wait(message, std::time::SystemTime::now())
            .map(|wait| i64::try_from(wait.as_millis()).unwrap_or(i64::MAX)),
        document_id = tracing::field::Empty,
        marked_damaged = tracing::field::Empty,
    )
)]
pub(super) async fn process_message_with<RunConvert, SendUpdate>(
    worker: &sqs_worker::SQSWorker,
    failed_documents: &impl FailedDocumentStore,
    message: &aws_sdk_sqs::types::Message,
    run_conversion: RunConvert,
    send_job_update: SendUpdate,
) -> anyhow::Result<()>
where
    RunConvert: AsyncFnOnce(&str, &ConvertQueueMessage) -> Result<(), ConvertError>,
    SendUpdate: AsyncFnOnce(DocxUploadJobResult<'_>) -> anyhow::Result<()>,
{
    tracing::info!("processing message");

    let job_id = if let Some(attributes) = message.message_attributes.as_ref() {
        let job_id = attributes
            .get("job_id")
            .map(|job_id| {
                tracing::trace!(job_id=?job_id, "found job_id in message attributes");
                job_id.string_value().unwrap_or_default()
            })
            .context("job_id should be a message attribute")?;

        job_id.to_string()
    } else {
        worker
            .cleanup_message(message)
            .await
            .context("failed to cleanup message")?;
        anyhow::bail!("required message attributes not found");
    };

    tracing::info!(job_id=%job_id, "message attributes");

    let req = if let Some(body) = message.body.as_ref() {
        tracing::trace!(job_id=%job_id, body=%body, "found body in message");
        serde_json::from_str::<ConvertQueueMessage>(body)
            .context("failed to deserialize message")?
    } else {
        worker
            .cleanup_message(message)
            .await
            .context("failed to cleanup message")?;
        anyhow::bail!("message body not provided");
    };

    let span = tracing::Span::current();
    if let Some(document_id) = document_id_for_span(&req) {
        span.record("document_id", document_id.as_str());
    }

    tracing::info!(job_id=%job_id, message_body=?req, "message body");

    let result = run_conversion(&job_id, &req).await;

    if let Err(e) = cleanup_folder(&job_id) {
        tracing::error!(error=?e, job_id=%job_id, "unable to cleanup folder");
    }

    // Mark the document before sending any failure job update so a client that
    // reloads on the notification sees `failed`/`damaged` rather than `pending`,
    // and a failed job-update call cannot skip the write on the last receive.
    if result
        .as_ref()
        .is_err_and(ConvertError::is_conversion_failure)
        && is_last_receive(sqs_worker::receive_count(message))
        && let Some(document_id) = word_document_id_for_failure(&req)
    {
        match failed_documents
            .mark_pending_docx_damaged(&document_id)
            .await
        {
            Ok(marked) => {
                span.record("marked_damaged", marked);
                if marked {
                    tracing::warn!(
                        job_id = %job_id,
                        document_id = %document_id,
                        "marked pending Word document damaged after final conversion failure"
                    );
                } else {
                    tracing::info!(
                        job_id = %job_id,
                        document_id = %document_id,
                        "document was not a pending Word document; left unchanged after final conversion failure"
                    );
                }
            }
            Err(e) => {
                tracing::error!(
                    error = ?e,
                    job_id = %job_id,
                    document_id = %document_id,
                    "unable to mark failed Word document damaged"
                );
            }
        }
    }

    if let Some(update) = job_update(&job_id, &req, result.is_ok()) {
        tracing::trace!(status=%update.status, "sending job update to lambda");
        send_job_update(update).await?;
    }

    result.map_err(ConvertError::into_anyhow)?;

    if let Err(e) = worker.cleanup_message(message).await {
        tracing::error!(error=?e, job_id=&job_id, "failed to cleanup message");
    }

    Ok(())
}

/// The job update to send for a finished conversion, if a client job is
/// waiting on it.
pub(super) fn job_update<'a>(
    job_id: &'a str,
    req: &ConvertQueueMessage,
    converted: bool,
) -> Option<DocxUploadJobResult<'a>> {
    if !req.notify_job || !is_docx_key(&req.from_key) {
        return None;
    }

    // TODO: will need to pass in job type to the convert message eventually
    let job_type = "docx_upload".into();

    if !converted {
        return Some(DocxUploadJobResult {
            job_id: Cow::Borrowed(job_id),
            status: "Failed".into(),
            job_type,
            data: DocxUploadJobData {
                error: true,
                message: Some("error converting document".to_string()),
                data: None,
            },
        });
    }

    Some(DocxUploadJobResult {
        job_id: Cow::Borrowed(job_id),
        status: "Completed".into(),
        job_type,
        data: DocxUploadJobData {
            error: false,
            message: None,
            data: Some(DocxUploadJobSuccessDataInner {
                converted: true,
                bom_parts: vec![BomPart {
                    sha: "bogus".to_string(),
                    path: "bogus".to_string(),
                    id: "bogus".to_string(),
                    document_bom_id: 1,
                }],
            }),
        },
    })
}

pub(crate) async fn convert(
    job_id: &str,
    req: &ConvertQueueMessage,
    s3_client: &s3_client::S3,
) -> Result<(), ConvertError> {
    let from_file_type =
        resolve_file_type(req.from_file_type, &req.from_key).map_err(ConvertError::Other)?;
    let to_file_type =
        resolve_file_type(req.to_file_type, &req.to_key).map_err(ConvertError::Other)?;

    let filter = get_lok_filter_from_file_types(&from_file_type, &to_file_type)
        .context("unable to get lok filter")
        .map_err(ConvertError::Other)?;

    let directory = format!("./{}", job_id);
    let in_file_path = format!("{directory}/IN.{}", from_file_type.as_str());
    let out_file_path = format!("{directory}/OUT.{}", to_file_type.as_str());

    // Make directory of job_id
    let file_content = s3_client
        .get(&req.from_bucket, &req.from_key)
        .await
        .context("unable to get object from S3")
        .map_err(ConvertError::Other)?;

    std::fs::create_dir(&directory)
        .map_err(|e| anyhow::anyhow!("unable to create directory {}: {}", directory, e))
        .map_err(ConvertError::Other)?;

    let mut file = File::create(&in_file_path)
        .context("unable to create input file")
        .map_err(ConvertError::Other)?;

    file.write_all(&file_content)
        .context("unable to write to input file")
        .map_err(ConvertError::Other)?;

    let max_wait = conversion_timeout(&from_file_type, &to_file_type);
    run_lok_conversion(
        job_id,
        &LOK_PATH,
        &in_file_path,
        &out_file_path,
        to_file_type.as_str(),
        &filter,
        max_wait,
    )
    .await?;

    let file_content = std::fs::read(out_file_path)
        .context("unable to read result file")
        .map_err(ConvertError::Other)?;

    s3_client
        .put(&req.to_bucket, &req.to_key, &file_content)
        .await
        .context("unable to upload file")
        .map_err(ConvertError::Other)?;

    Ok(())
}

/// The `UserInstallation` URL that gives a conversion its own LibreOffice
/// profile inside `job_folder`, so removing the folder removes the profile.
///
/// The worker runs several conversions at once, and LibreOffice crashes while
/// starting (`DeploymentException`) when children initialize one shared
/// profile together.
pub(super) fn lok_user_installation(job_folder: &Path) -> anyhow::Result<String> {
    url::Url::from_file_path(job_folder.join(LOK_PROFILE_DIR))
        .map(String::from)
        .map_err(|()| anyhow::anyhow!("job folder must be an absolute path"))
}

/// Milliseconds since `start`, as a number the JSON log keeps numeric.
fn elapsed_ms(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Free bytes available to an unprivileged process on `path`'s filesystem.
pub(super) fn available_disk_bytes(path: &Path) -> Option<u64> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat: nix::libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { nix::libc::statvfs(c_path.as_ptr(), &mut stat) };
    if rc != 0 {
        tracing::warn!(
            error = %std::io::Error::last_os_error(),
            "statvfs failed on job folder"
        );
        return None;
    }
    #[allow(
        clippy::unnecessary_cast,
        reason = "statvfs fields are u32 on macOS and u64 on Linux"
    )]
    let block_size = if stat.f_frsize > 0 {
        stat.f_frsize as u64
    } else {
        stat.f_bsize as u64
    };
    #[allow(
        clippy::unnecessary_cast,
        reason = "statvfs f_bavail is u32 on macOS and u64 on Linux"
    )]
    Some((stat.f_bavail as u64).saturating_mul(block_size))
}

/// Returns whether `free_disk_bytes` proves at least
/// [`MIN_FREE_DISK_BYTES_FOR_DAMAGED`] bytes are available. An unmeasured disk
/// (`None`, when `statvfs` fails) is treated as insufficient so a host
/// filesystem error cannot mark a valid upload `damaged`.
pub(super) fn has_sufficient_disk_space(free_disk_bytes: Option<u64>) -> bool {
    free_disk_bytes.is_some_and(|free| free >= MIN_FREE_DISK_BYTES_FOR_DAMAGED)
}

/// Chooses the child exit code when LibreOffice fails to load or save a
/// document, preserving disk-exhaustion or `statvfs`-failure evidence captured
/// in the child before `_exit` frees unlinked temp files or a sibling job
/// removes its folder.
pub(super) fn conversion_failure_exit_code(free_disk_bytes: Option<u64>) -> i32 {
    if has_sufficient_disk_space(free_disk_bytes) {
        EXIT_CONVERSION_FAILED
    } else {
        EXIT_LOW_DISK_SPACE
    }
}

pub(super) fn classify_child_status(
    job_id: &str,
    child: nix::unistd::Pid,
    status: nix::sys::wait::WaitStatus,
    timed_out: bool,
    lok_ready: bool,
    low_disk_space: bool,
) -> Result<(), ConvertError> {
    use nix::sys::signal::Signal;
    use nix::sys::wait::WaitStatus;

    match status {
        WaitStatus::Exited(_, 0) => {
            tracing::debug!(job_id=%job_id, "pid {} completed", child);
            Ok(())
        }
        // Check explicit host/init/disk/stop outcomes before `timed_out`: because
        // `waitid` uses `WNOWAIT`, a child that exited with `EXIT_LOK_INIT_FAILED`,
        // `EXIT_LOW_DISK_SPACE`, or SIGTERM/SIGINT right as the timeout fired
        // keeps that status.
        WaitStatus::Exited(_, EXIT_LOK_INIT_FAILED)
        | WaitStatus::Signaled(_, Signal::SIGTERM | Signal::SIGINT, _) => {
            tracing::error!(job_id=%job_id, status=?status, "conversion failed with non-zero status code");
            Err(ConvertError::Other(anyhow::anyhow!("conversion failed")))
        }
        WaitStatus::Exited(_, EXIT_LOW_DISK_SPACE) => {
            tracing::error!(
                job_id=%job_id,
                status=?status,
                low_disk_space=true,
                "conversion failed with non-zero status code"
            );
            Err(ConvertError::Other(anyhow::anyhow!("conversion failed")))
        }
        // An untimed-out SIGKILL comes from outside the conversion (such as
        // the cgroup OOM killer); document crashes raise SIGSEGV/SIGABRT/etc.
        WaitStatus::Signaled(_, Signal::SIGKILL, _) if !timed_out => {
            tracing::error!(job_id=%job_id, status=?status, "conversion failed with non-zero status code");
            Err(ConvertError::Other(anyhow::anyhow!("conversion failed")))
        }
        // Any crash or timeout before `Office::new` completed belongs to LOK
        // initialization or the task disk, not the document.
        status if !lok_ready => {
            tracing::error!(job_id=%job_id, status=?status, "conversion failed with non-zero status code");
            Err(ConvertError::Other(anyhow::anyhow!("conversion failed")))
        }
        // A filled ephemeral disk makes LibreOffice return opaque load/save
        // failures; do not blame the document when free space is exhausted.
        status if low_disk_space => {
            tracing::error!(
                job_id=%job_id,
                status=?status,
                low_disk_space=true,
                "conversion failed with non-zero status code"
            );
            Err(ConvertError::Other(anyhow::anyhow!("conversion failed")))
        }
        // A timeout isn't evidence of damage: with `Batch=true`, damaged
        // packages fail fast instead of hanging on dialogs, while a valid but
        // large/slow document should stay `pending` (keeping Download, Try
        // again, and backfill eligibility).
        status if timed_out => {
            tracing::error!(job_id=%job_id, status=?status, "conversion failed with non-zero status code");
            Err(ConvertError::Other(anyhow::anyhow!("conversion failed")))
        }
        status => {
            tracing::error!(job_id=%job_id, status=?status, "conversion failed with non-zero status code");
            Err(ConvertError::ConversionFailed(anyhow::anyhow!(
                "conversion failed"
            )))
        }
    }
}

/// Converts `in_file_path` to `out_file_path` with LibreOfficeKit in a forked
/// child process, killing it after `max_wait`.
///
/// The child process keeps a LibreOffice crash or hang from taking down the
/// worker. LibreOffice writes its scratch files and its user profile into the
/// input file's folder, so removing that folder cleans up after the child
/// however it ended.
pub(crate) async fn run_lok_conversion(
    job_id: &str,
    office_path: &str,
    in_file_path: &str,
    out_file_path: &str,
    to_format: &str,
    filter: &str,
    max_wait: Duration,
) -> Result<(), ConvertError> {
    let job_folder = Path::new(in_file_path)
        .parent()
        .map(std::path::absolute)
        .context("input file should be inside a job folder")
        .map_err(ConvertError::Other)?
        .context("unable to resolve job folder")
        .map_err(ConvertError::Other)?;
    let user_installation = lok_user_installation(&job_folder).map_err(ConvertError::Other)?;
    let lok_ready_path = job_folder.join(LOK_READY_MARKER);

    let child = match unsafe { fork() } {
        Ok(ForkResult::Parent { child }) => {
            tracing::info!(job_id=%job_id, "parent process: spawned child with PID: {}", child);
            child
        }
        Ok(ForkResult::Child) => unsafe {
            tracing::info!(job_id=%job_id, "child process: initializing lok");
            let result: Result<(), (i32, anyhow::Error)> = (|| {
                std::env::set_var("SAL_LOG", "");
                // LibreOffice deletes its TMPDIR scratch files only in its own
                // teardown, which a child killed at its timeout, crashed, or
                // ended with `_exit` below never runs.
                std::env::set_var("TMPDIR", &job_folder);
                std::env::set_var("UserInstallation", &user_installation);

                let started = Instant::now();
                let office = Office::new(office_path)
                    .map_err(|e| anyhow::anyhow!(e))
                    .context("unable to initialize lok")
                    .map_err(|e| (EXIT_LOK_INIT_FAILED, e))?;
                tracing::info!(job_id=%job_id, init_ms=elapsed_ms(started), "child process: lok initialized");
                if let Err(e) =
                    File::create(&lok_ready_path).context("unable to record lok ready marker")
                {
                    std::mem::forget(office);
                    return Err((EXIT_LOK_INIT_FAILED, e));
                }

                let loading = Instant::now();
                let document = match office
                    .load_document_with_options(in_file_path, LOK_LOAD_OPTIONS)
                    .map_err(|e| anyhow::anyhow!(e))
                    .context("unable to load document")
                {
                    Ok(document) => document,
                    Err(e) => {
                        let exit_code =
                            conversion_failure_exit_code(available_disk_bytes(&job_folder));
                        std::mem::forget(office);
                        return Err((exit_code, e));
                    }
                };
                tracing::info!(job_id=%job_id, load_ms=elapsed_ms(loading), "child process: document loaded");

                let saving = Instant::now();
                if let Err(e) = document
                    .save_as(out_file_path, to_format, filter)
                    .map_err(|e| anyhow::anyhow!(e))
                    .context("unable to save document")
                {
                    let exit_code = conversion_failure_exit_code(available_disk_bytes(&job_folder));
                    std::mem::forget(document);
                    std::mem::forget(office);
                    return Err((exit_code, e));
                }
                tracing::info!(job_id=%job_id, save_ms=elapsed_ms(saving), "child process: document saved");

                // The child exits right after this, so skip LibreOffice's
                // teardown: Writer can crash while destroying a document it
                // has already saved, which would fail a finished conversion.
                std::mem::forget(document);
                std::mem::forget(office);

                Ok(())
            })();

            match result {
                // `_exit` skips LibreOffice's exit handlers, which can hang
                // after a fork from a multithreaded process or after skipping
                // teardown above.
                Ok(_) => _exit(0),
                Err((code, e)) => {
                    tracing::error!(job_id=%job_id, error=?e, "unable to convert");
                    let _ = std::io::stdout().flush();
                    let _ = std::io::stderr().flush();
                    _exit(code)
                }
            }
        },
        Err(err) => {
            tracing::error!(job_id=%job_id, error=?err, "fork failed");
            return Err(ConvertError::Other(anyhow::anyhow!("fork failed")));
        }
    };

    // The wait runs on a blocking thread, so a long conversion holds no
    // runtime worker and the other conversions, receives and requests keep
    // running beside it. At the timeout the child is killed, which ends the
    // wait. It runs in a task of its own, so the kill still happens when the
    // caller stops waiting (an HTTP client that disconnects drops its
    // request). `WNOWAIT` leaves an exited child unreaped until after the
    // kill, so its pid cannot have gone to another process.
    let wait = {
        let job_id = job_id.to_owned();
        async move {
            let mut exited = tokio::task::spawn_blocking(move || {
                nix::sys::wait::waitid(
                    nix::sys::wait::Id::Pid(child),
                    nix::sys::wait::WaitPidFlag::WEXITED | nix::sys::wait::WaitPidFlag::WNOWAIT,
                )
            });
            let (timed_out, exited) = match tokio::time::timeout(max_wait, &mut exited).await {
                Ok(exited) => (false, exited),
                Err(_) => {
                    tracing::error!(job_id=%job_id, wait_sites=%wait_sites::describe(child), "conversion timed out");
                    if let Err(e) = nix::sys::signal::kill(child, nix::sys::signal::Signal::SIGKILL)
                    {
                        tracing::error!(job_id=%job_id, error=?e, "failed to kill child process {}", child);
                    }
                    (true, exited.await)
                }
            };
            exited.context("waiting for the conversion child failed")??;
            anyhow::Ok((timed_out, nix::sys::wait::waitpid(child, None)?))
        }
    };

    match tokio::spawn(wait.in_current_span())
        .await
        .context("waiting for the conversion child failed")
        .map_err(ConvertError::Other)?
    {
        Ok((timed_out, status)) => {
            let low_disk_space = !matches!(status, nix::sys::wait::WaitStatus::Exited(_, 0))
                && !has_sufficient_disk_space(available_disk_bytes(&job_folder));
            classify_child_status(
                job_id,
                child,
                status,
                timed_out,
                lok_ready_path.exists(),
                low_disk_space,
            )
        }
        Err(e) => {
            tracing::error!(job_id=%job_id, error=?e, "unable to wait for the conversion child");
            Err(ConvertError::Other(anyhow::anyhow!("conversion failed")))
        }
    }
}
