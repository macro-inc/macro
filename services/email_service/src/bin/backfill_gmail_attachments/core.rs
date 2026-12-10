mod target;
#[cfg(test)]
mod test;

use std::future::Future;

use bytes::Bytes;
use chrono::{DateTime, Utc};
use futures::stream::{self, StreamExt};
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use serde::{Serialize, Serializer};
use uuid::Uuid;

pub(crate) use target::{
    BackfillMode, ConfigError, FusionauthApiKey, FusionauthIdentityProviderId, GmailAccessToken,
    GmailClientId, GmailClientSecret, InternalAuthKey, SslMode, TargetRefusal, UploadConcurrency,
    ValidatedDssUrl, ValidatedFusionauthBaseUrl, ValidatedPostgresTarget, confirmation_scope,
    parse_postgres_url, parse_upload_concurrency, resolve_dss_url, resolve_fusionauth_base_url,
    resolve_macro_ids, resolve_upload_concurrency, validate_ambient_environment,
    validate_fusionauth_api_key, validate_fusionauth_identity_provider_id,
    validate_gmail_client_id, validate_gmail_client_secret, validate_internal_auth_key,
    validate_presigned_upload_url, validate_process_overrides,
};
#[cfg(test)]
pub(crate) use target::{
    DEFAULT_UPLOAD_CONCURRENCY, MAX_UPLOAD_CONCURRENCY, same_environment, validate_dss_url,
    validate_fusionauth_base_url,
};

/// Process-level outcome mapped exhaustively to an exit status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    PartialFailure,
    OperationalFailure,
    Refused,
}

/// Pending Gmail document attachment candidate awaiting upload to DSS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PendingAttachment {
    pub(crate) link_id: Uuid,
    pub(crate) attachment_db_id: Uuid,
    pub(crate) email_provider_id: String,
    pub(crate) provider_attachment_id: String,
    pub(crate) mime_type: String,
    pub(crate) filename: Option<String>,
    pub(crate) internal_date_ts: DateTime<Utc>,
}

/// Sanitized outcome when downloading an attachment from Gmail fails.
#[derive(Debug)]
pub(crate) enum GmailDownloadError {
    /// Non-fatal Gmail HTTP status (`400`, `404`, or `500`) skipped cleanly.
    Skipped { status_code: u16 },
    /// Sanitized failure counted against the user and overall run without panicking.
    Failed(Report),
}

/// Sanitized outcome when uploading an attachment to DSS and presigned storage fails.
#[derive(Debug)]
pub(crate) enum DssUploadError {
    /// Non-fatal skip (unsupported file extension, missing filename, or deleted attachment).
    Skipped { reason: &'static str },
    /// Sanitized failure counted against the user and overall run without panicking.
    Failed(Report),
}

/// Narrow outbound port for reading candidate attachments and checking existing DSS links.
pub(crate) trait AttachmentBackfillStore: Send + Sync {
    fn fetch_pending_attachments(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<PendingAttachment>, Report>> + Send;

    fn attachment_exists_in_dss(
        &self,
        link_id: Uuid,
        attachment_db_id: Uuid,
    ) -> impl Future<Output = Result<bool, Report>> + Send;
}

/// Narrow outbound port for acquiring a user's Gmail access token and downloading attachment bytes.
pub(crate) trait GmailAttachmentSource: Send + Sync {
    fn acquire_access_token(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<GmailAccessToken, Report>> + Send;

    fn download_attachment(
        &self,
        access_token: &GmailAccessToken,
        attachment: &PendingAttachment,
    ) -> impl Future<Output = Result<Bytes, GmailDownloadError>> + Send;
}

/// Narrow outbound port for creating a DSS document record and uploading bytes to presigned storage.
pub(crate) trait DssAttachmentUploader: Send + Sync {
    fn upload_attachment(
        &self,
        macro_id: &MacroUserIdStr<'_>,
        attachment: &PendingAttachment,
        bytes: Bytes,
    ) -> impl Future<Output = Result<(), DssUploadError>> + Send;
}

/// Metadata identifying the attachment backfill run included in the structured report.
#[derive(Clone, Debug)]
pub(crate) struct BackfillRequest {
    pub(crate) environment: Environment,
    pub(crate) mode: BackfillMode,
    pub(crate) database: String,
    pub(crate) dss_url: String,
    pub(crate) fusionauth_base_url: Option<String>,
    pub(crate) upload_concurrency: UploadConcurrency,
}

/// Per-user execution status recorded in the structured report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum UserStatus {
    Planned,
    Ok,
    NoAttachments,
    PartialFailure,
    Failed,
}

impl UserStatus {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Ok => "ok",
            Self::NoAttachments => "no-attachments",
            Self::PartialFailure => "partial-failure",
            Self::Failed => "failed",
        }
    }
}

/// Per-user result recorded in the structured report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct UserResult {
    pub(crate) macro_id: MacroUserIdStr<'static>,
    pub(crate) status: UserStatus,
    pub(crate) pending_attachments: usize,
    pub(crate) uploaded_attachments: usize,
    pub(crate) skipped_attachments: usize,
    pub(crate) failed_attachments: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) error: Option<String>,
}

/// Structured report written to stdout (human text or single-line JSON).
#[derive(Clone, Debug, Serialize)]
pub(crate) struct BackfillReport {
    #[serde(serialize_with = "serialize_environment")]
    pub(crate) environment: Environment,
    #[serde(serialize_with = "serialize_mode")]
    pub(crate) mode: BackfillMode,
    pub(crate) database: String,
    pub(crate) dss_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) fusionauth_base_url: Option<String>,
    pub(crate) upload_concurrency: usize,
    pub(crate) total_users: usize,
    pub(crate) succeeded_users: usize,
    pub(crate) users_without_attachments: usize,
    pub(crate) failed_users: usize,
    pub(crate) total_pending_attachments: usize,
    pub(crate) total_uploaded_attachments: usize,
    pub(crate) total_skipped_attachments: usize,
    pub(crate) total_failed_attachments: usize,
    pub(crate) results: Vec<UserResult>,
}

impl BackfillReport {
    pub(crate) fn from_results(request: BackfillRequest, results: Vec<UserResult>) -> Self {
        let total_users = results.len();
        let mut succeeded_users = 0usize;
        let mut users_without_attachments = 0usize;
        let mut failed_users = 0usize;
        let mut total_pending_attachments = 0usize;
        let mut total_uploaded_attachments = 0usize;
        let mut total_skipped_attachments = 0usize;
        let mut total_failed_attachments = 0usize;

        for item in &results {
            match item.status {
                UserStatus::Planned | UserStatus::Ok => {
                    succeeded_users += 1;
                }
                UserStatus::NoAttachments => {
                    succeeded_users += 1;
                    users_without_attachments += 1;
                }
                UserStatus::PartialFailure | UserStatus::Failed => {
                    failed_users += 1;
                }
            }

            total_pending_attachments += item.pending_attachments;
            total_uploaded_attachments += item.uploaded_attachments;
            total_skipped_attachments += item.skipped_attachments;
            total_failed_attachments += item.failed_attachments;
        }

        Self {
            environment: request.environment,
            mode: request.mode,
            database: request.database,
            dss_url: request.dss_url,
            fusionauth_base_url: request.fusionauth_base_url,
            upload_concurrency: request.upload_concurrency.get(),
            total_users,
            succeeded_users,
            users_without_attachments,
            failed_users,
            total_pending_attachments,
            total_uploaded_attachments,
            total_skipped_attachments,
            total_failed_attachments,
            results,
        }
    }

    /// Map aggregate report counts to a process-level outcome.
    pub(crate) fn outcome(&self) -> Outcome {
        if self.failed_users > 0 || self.total_failed_attachments > 0 {
            return Outcome::PartialFailure;
        }

        Outcome::Success
    }
}

fn serialize_environment<S: Serializer>(
    environment: &Environment,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&environment.to_string())
}

fn serialize_mode<S: Serializer>(mode: &BackfillMode, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(mode.label())
}

/// Run read-only dry-run planning through the store port only.
///
/// Logs and spans never record raw macro IDs, email addresses, or secrets.
#[tracing::instrument(
    name = "email.backfill_gmail_attachments.dry_run",
    skip_all,
    fields(
        environment = %request.environment,
        mode = request.mode.label(),
        users = macro_ids.len(),
        failed_users = tracing::field::Empty
    )
)]
pub(crate) async fn run_dry_run<S: AttachmentBackfillStore>(
    store: &S,
    request: BackfillRequest,
    macro_ids: Vec<MacroUserIdStr<'static>>,
) -> BackfillReport {
    tracing::info!(
        environment = %request.environment,
        database = %request.database,
        dss_url = %request.dss_url,
        users = macro_ids.len(),
        upload_concurrency = request.upload_concurrency.get(),
        mode = request.mode.label(),
        "attachment backfill dry-run starting"
    );

    let mut results = Vec::with_capacity(macro_ids.len());
    for (index, macro_id) in macro_ids.into_iter().enumerate() {
        let result = match store.fetch_pending_attachments(&macro_id).await {
            Ok(pending) => {
                let count = pending.len();
                let status = if count == 0 {
                    UserStatus::NoAttachments
                } else {
                    UserStatus::Planned
                };
                tracing::info!(
                    user_index = index + 1,
                    pending_attachments = count,
                    "planned pending attachments for user"
                );
                UserResult {
                    macro_id,
                    status,
                    pending_attachments: count,
                    uploaded_attachments: 0,
                    skipped_attachments: 0,
                    failed_attachments: 0,
                    error: None,
                }
            }
            Err(error) => {
                let reason = error.format_current_context().to_string();
                tracing::warn!(
                    user_index = index + 1,
                    error = %reason,
                    "failed to query pending attachments for user"
                );
                UserResult {
                    macro_id,
                    status: UserStatus::Failed,
                    pending_attachments: 0,
                    uploaded_attachments: 0,
                    skipped_attachments: 0,
                    failed_attachments: 0,
                    error: Some(reason),
                }
            }
        };

        results.push(result);
    }

    let report = BackfillReport::from_results(request, results);
    tracing::Span::current().record("failed_users", report.failed_users);
    tracing::info!(
        environment = %report.environment,
        mode = report.mode.label(),
        users = report.total_users,
        pending_attachments = report.total_pending_attachments,
        failed_users = report.failed_users,
        "attachment backfill dry-run finished"
    );

    report
}

enum AttachmentOutcome {
    Uploaded,
    Skipped,
    Failed,
}

/// Run the live attachment backfill use case through the narrow outbound ports.
///
/// Logs and spans never record raw macro IDs, email addresses, filenames, tokens, or secrets.
#[tracing::instrument(
    name = "email.backfill_gmail_attachments.execute",
    skip_all,
    fields(
        environment = %request.environment,
        mode = request.mode.label(),
        users = macro_ids.len(),
        upload_concurrency = request.upload_concurrency.get(),
        failed_users = tracing::field::Empty
    )
)]
pub(crate) async fn run_execute<S, G, U>(
    store: &S,
    gmail: &G,
    dss: &U,
    request: BackfillRequest,
    macro_ids: Vec<MacroUserIdStr<'static>>,
) -> BackfillReport
where
    S: AttachmentBackfillStore,
    G: GmailAttachmentSource,
    U: DssAttachmentUploader,
{
    tracing::info!(
        environment = %request.environment,
        database = %request.database,
        dss_url = %request.dss_url,
        users = macro_ids.len(),
        upload_concurrency = request.upload_concurrency.get(),
        mode = request.mode.label(),
        "attachment backfill starting"
    );

    let concurrency = request.upload_concurrency.get();
    let mut results = Vec::with_capacity(macro_ids.len());

    for (index, macro_id) in macro_ids.into_iter().enumerate() {
        let user_result =
            process_user_execute(store, gmail, dss, index + 1, macro_id, concurrency).await;
        results.push(user_result);
    }

    let report = BackfillReport::from_results(request, results);
    tracing::Span::current().record("failed_users", report.failed_users);
    tracing::info!(
        environment = %report.environment,
        mode = report.mode.label(),
        users = report.total_users,
        pending_attachments = report.total_pending_attachments,
        uploaded_attachments = report.total_uploaded_attachments,
        skipped_attachments = report.total_skipped_attachments,
        failed_attachments = report.total_failed_attachments,
        failed_users = report.failed_users,
        "attachment backfill finished"
    );

    report
}

#[tracing::instrument(
    name = "email.backfill_gmail_attachments.user",
    skip_all,
    fields(
        user_index,
        pending_attachments = tracing::field::Empty,
        uploaded_attachments = tracing::field::Empty,
        skipped_attachments = tracing::field::Empty,
        failed_attachments = tracing::field::Empty
    )
)]
async fn process_user_execute<S, G, U>(
    store: &S,
    gmail: &G,
    dss: &U,
    user_index: usize,
    macro_id: MacroUserIdStr<'static>,
    upload_concurrency: usize,
) -> UserResult
where
    S: AttachmentBackfillStore,
    G: GmailAttachmentSource,
    U: DssAttachmentUploader,
{
    let pending = match store.fetch_pending_attachments(&macro_id).await {
        Ok(items) => items,
        Err(error) => {
            let reason = error.format_current_context().to_string();
            tracing::warn!(user_index, error = %reason, "failed to fetch pending attachments");
            return UserResult {
                macro_id,
                status: UserStatus::Failed,
                pending_attachments: 0,
                uploaded_attachments: 0,
                skipped_attachments: 0,
                failed_attachments: 0,
                error: Some(reason),
            };
        }
    };

    let pending_count = pending.len();
    tracing::Span::current().record("pending_attachments", pending_count);

    if pending.is_empty() {
        tracing::info!(user_index, "no pending attachments for user");
        return UserResult {
            macro_id,
            status: UserStatus::NoAttachments,
            pending_attachments: 0,
            uploaded_attachments: 0,
            skipped_attachments: 0,
            failed_attachments: 0,
            error: None,
        };
    }

    let access_token = match gmail.acquire_access_token(&macro_id).await {
        Ok(token) => token,
        Err(error) => {
            let reason = error.format_current_context().to_string();
            tracing::warn!(user_index, error = %reason, "failed to acquire Gmail access token");
            return UserResult {
                macro_id,
                status: UserStatus::Failed,
                pending_attachments: pending_count,
                uploaded_attachments: 0,
                skipped_attachments: 0,
                failed_attachments: 0,
                error: Some(reason),
            };
        }
    };

    tracing::info!(
        user_index,
        pending_attachments = pending_count,
        upload_concurrency,
        "starting concurrent attachment backfill for user"
    );

    let user_ctx = UserUploadContext {
        macro_id: &macro_id,
        access_token: &access_token,
        user_index,
    };
    let outcomes: Vec<AttachmentOutcome> = stream::iter(pending.into_iter().enumerate())
        .map(|(attachment_index, attachment)| async move {
            process_single_attachment(store, gmail, dss, user_ctx, attachment_index, &attachment)
                .await
        })
        .buffer_unordered(upload_concurrency)
        .collect()
        .await;

    let mut uploaded = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    for outcome in outcomes {
        match outcome {
            AttachmentOutcome::Uploaded => uploaded += 1,
            AttachmentOutcome::Skipped => skipped += 1,
            AttachmentOutcome::Failed => failed += 1,
        }
    }

    let span = tracing::Span::current();
    span.record("uploaded_attachments", uploaded);
    span.record("skipped_attachments", skipped);
    span.record("failed_attachments", failed);

    tracing::info!(
        user_index,
        pending_attachments = pending_count,
        uploaded_attachments = uploaded,
        skipped_attachments = skipped,
        failed_attachments = failed,
        "completed attachment backfill for user"
    );

    let (status, error) = if failed == 0 {
        (UserStatus::Ok, None)
    } else {
        (
            UserStatus::PartialFailure,
            Some(format!("{failed} attachment(s) failed")),
        )
    };

    UserResult {
        macro_id,
        status,
        pending_attachments: pending_count,
        uploaded_attachments: uploaded,
        skipped_attachments: skipped,
        failed_attachments: failed,
        error,
    }
}

#[derive(Clone, Copy)]
struct UserUploadContext<'a> {
    macro_id: &'a MacroUserIdStr<'static>,
    access_token: &'a GmailAccessToken,
    user_index: usize,
}

async fn process_single_attachment<S, G, U>(
    store: &S,
    gmail: &G,
    dss: &U,
    user: UserUploadContext<'_>,
    attachment_index: usize,
    attachment: &PendingAttachment,
) -> AttachmentOutcome
where
    S: AttachmentBackfillStore,
    G: GmailAttachmentSource,
    U: DssAttachmentUploader,
{
    let user_index = user.user_index;
    match store
        .attachment_exists_in_dss(attachment.link_id, attachment.attachment_db_id)
        .await
    {
        Ok(true) => {
            tracing::debug!(
                user_index,
                attachment_index,
                attachment_id = %attachment.attachment_db_id,
                "skipping attachment that already exists in DSS"
            );
            return AttachmentOutcome::Skipped;
        }
        Ok(false) => {}
        Err(error) => {
            tracing::warn!(
                user_index,
                attachment_index,
                attachment_id = %attachment.attachment_db_id,
                error = %error.format_current_context(),
                "failed to check whether attachment already exists in DSS"
            );
            return AttachmentOutcome::Failed;
        }
    }

    let bytes = match gmail
        .download_attachment(user.access_token, attachment)
        .await
    {
        Ok(data) => data,
        Err(GmailDownloadError::Skipped { status_code }) => {
            tracing::warn!(
                user_index,
                attachment_index,
                attachment_id = %attachment.attachment_db_id,
                status_code,
                "skipping attachment after non-fatal Gmail status"
            );
            return AttachmentOutcome::Skipped;
        }
        Err(GmailDownloadError::Failed(error)) => {
            tracing::warn!(
                user_index,
                attachment_index,
                attachment_id = %attachment.attachment_db_id,
                error = %error.format_current_context(),
                "failed to download attachment from Gmail"
            );
            return AttachmentOutcome::Failed;
        }
    };

    match dss
        .upload_attachment(user.macro_id, attachment, bytes)
        .await
    {
        Ok(()) => {
            tracing::debug!(
                user_index,
                attachment_index,
                attachment_id = %attachment.attachment_db_id,
                "uploaded attachment to DSS"
            );
            AttachmentOutcome::Uploaded
        }
        Err(DssUploadError::Skipped { reason }) => {
            tracing::warn!(
                user_index,
                attachment_index,
                attachment_id = %attachment.attachment_db_id,
                reason,
                "skipping attachment during DSS upload"
            );
            AttachmentOutcome::Skipped
        }
        Err(DssUploadError::Failed(error)) => {
            tracing::warn!(
                user_index,
                attachment_index,
                attachment_id = %attachment.attachment_db_id,
                error = %error.format_current_context(),
                "failed to upload attachment to DSS"
            );
            AttachmentOutcome::Failed
        }
    }
}
