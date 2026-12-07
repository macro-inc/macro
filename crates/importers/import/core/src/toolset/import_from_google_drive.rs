//! The Google Drive import tool.
use super::{ImportToolContext, NotionImportAction, import_error, tool_error};
use crate::{
    models::{DriveReport, ImportSource, NotionImportReport, RunStatus},
    ports::ImportError,
    service::WorkspaceImporter,
};
use ai_toolset::{
    AsyncTool, RequestContext, ServiceContext, ToolAnnotated, ToolAnnotations, ToolResult,
};
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Plan, inspect or cancel a read-only Google Drive import.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(
    title = "ImportFromGoogleDrive",
    description = "Import the user's connected Google Drive (My Drive) into their own Macro: folders become folders with the same nesting under one Google Drive folder, Google Docs become documents, Sheets and Slides become Excel and PowerPoint files, and uploaded files (PDFs, images, Office files) are copied byte for byte. Files over 50 MB, shortcuts, Forms and other Google types with nothing to import, and file types Macro cannot store are listed as skipped. Plan reads the Drive through the user's connected Google Drive account; nothing is written to Drive. Everything is imported privately for the user, so there is no sharing question. Present the plan immediately with PresentReview kind import, drafts [{source: google_drive}], even while it is running. Do not poll status or recreate files with other tools. Nothing is written until approval. Once the plan is ready, ask Should I kick it off? If the user says yes, approve it with DecideReview (a submit decision) using the review id. While it is still being planned, do not ask or approve: the user approves it on the card once it is ready. Status reports progress; cancel stops this import and keeps what was already written."
)]
pub struct ImportFromGoogleDrive {
    /// Plan, status or cancel.
    pub action: NotionImportAction,
}

/// Where a Google Drive import stands and what the agent should do next.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GoogleDriveImportResponse {
    /// Whether the Google Drive import is available to this user. `false`
    /// while it is not rolled out to them: nothing was read, and `message`
    /// says to use the connector-based import instead.
    pub available: bool,
    /// Ledger report with Drive counts, sizes and losses.
    pub report: NotionImportReport,
    /// Guidance on presenting or approving the current plan.
    pub message: String,
}

/// What the agent is told when the Drive import is not rolled out to the user.
const NOT_AVAILABLE: &str = "This Google Drive import is not available for this account yet, and nothing was read from Google Drive. Do not retry it. Import from Google Drive the way you would without it: use the user's connected Google Drive tools to find their recent documents and files, ask which ones to bring over, and create them in Macro.";

/// Added to a status or cancel answer while the Drive import is not rolled
/// out to the user.
const TURNED_OFF: &str = "The Google Drive import is not available for this account now: do not plan or approve it again; import from Google Drive with the user's connected Google Drive tools instead.";

impl ToolAnnotated for ImportFromGoogleDrive {
    const ANNOTATIONS: ToolAnnotations =
        ToolAnnotations::additive("Import from Google Drive").with_open_world();
}

#[async_trait]
impl<T: WorkspaceImporter> AsyncTool<ImportToolContext<T>> for ImportFromGoogleDrive {
    type Output = GoogleDriveImportResponse;

    #[tracing::instrument(skip_all, fields(action = ?self.action), err)]
    async fn call(
        &self,
        context: ServiceContext<ImportToolContext<T>>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        let service = context.require_service()?;
        let user = &request.user_id;
        let source = ImportSource::GoogleDrive;
        let available = service.workspace_import_rolled_out(user, source).await;
        let report = match self.action {
            NotionImportAction::Plan => {
                service
                    .prepare_workspace_import(user, source, None, Duration::from_secs(5))
                    .await
            }
            NotionImportAction::Status => service.workspace_import_report(user, source).await,
            NotionImportAction::Cancel => match service.cancel_workspace_import(user, source).await
            {
                Ok(_) => service.workspace_import_report(user, source).await,
                Err(error) => Err(error),
            },
        };
        respond(self.action, available, report)
    }
}

/// The tool's answer to `action`'s outcome. The import not being rolled out
/// to the user is an answer, not a failure: the agent goes on with the
/// connector-based import. While it is not, status and cancel still answer
/// for a run already there (cancel only stops work), marked unavailable.
fn respond(
    action: NotionImportAction,
    available: bool,
    report: Result<NotionImportReport, ImportError>,
) -> ToolResult<GoogleDriveImportResponse> {
    let report = match report {
        Err(
            ImportError::NotRolledOut(ImportSource::GoogleDrive)
            | ImportError::SourceUnavailable(ImportSource::GoogleDrive),
        ) => {
            return Ok(GoogleDriveImportResponse {
                available: false,
                report: NotionImportReport::default(),
                message: NOT_AVAILABLE.to_owned(),
            });
        }
        report => report,
    }
    .map_err(|error| match error {
            ImportError::Drive(import_drive_core::DriveError::NotConnected) => tool_error(
                "Google Drive is not connected. Ask the user to connect Google Drive, then plan again."
                    .into(),
                error,
            ),
            ImportError::Drive(
                import_drive_core::DriveError::MissingScope
                | import_drive_core::DriveError::AccessLost,
            ) => tool_error(
                "The Google Drive connection may not read files. Ask the user to reconnect Google Drive, then plan again."
                    .into(),
                error,
            ),
            other => import_error("Google Drive import failed", other),
        })?;
    let mut message = message(action, &report);
    if !available {
        message.push(' ');
        message.push_str(TURNED_OFF);
    }
    Ok(GoogleDriveImportResponse {
        available,
        report,
        message,
    })
}

fn counts(drive: Option<&DriveReport>) -> String {
    let Some(drive) = drive else {
        return "nothing to import".into();
    };
    format!(
        "{} folders, {} documents and {} files ({} MB to download)",
        drive.folders,
        drive.documents,
        drive.files,
        drive.bytes.div_ceil(1024 * 1024)
    )
}

fn message(action: NotionImportAction, report: &NotionImportReport) -> String {
    let present = "PresentReview (kind \"import\", title \"Import from Google Drive\", drafts [{\"source\":\"google_drive\"}])";
    match (action, report.status) {
        (NotionImportAction::Cancel, _) => format!(
            "The Google Drive import is stopped. {} items already written stay in Macro.",
            report.imported
        ),
        (_, Some(RunStatus::Running)) => format!(
            "Reading Google Drive in the background. Present the review now with {present}; it fills in as planning runs, and the user can approve it on the card once it is ready. Do not wait or poll status. Do not offer to start it once it is ready, and do not call DecideReview while it is still being planned: a yes now cannot approve a plan that does not exist yet, and nothing acts on it later. If they ask you to start it before it is ready, tell them it is still being planned and that they approve it on the card, or ask you again, once it is ready."
        ),
        (_, Some(RunStatus::Ready)) => format!(
            "The Google Drive plan has {}; {} skipped. Present it with {present} if not presented yet. Nothing is written until approval. Ask \"Should I kick it off?\"; if they say yes, approve it with DecideReview (a submit decision).",
            counts(report.drive.as_ref()),
            report.skip,
        ),
        (_, Some(RunStatus::Importing)) => format!(
            "Importing Google Drive: {} written, {} being written. The presenting session receives review.settled when it ends.",
            report.imported, report.writing
        ),
        (_, Some(RunStatus::Completed)) => format!(
            "The Google Drive import finished: {} items written; {} failed.{}",
            report.imported,
            report.failures.len(),
            report
                .error
                .as_ref()
                .map(|error| format!(" {error}"))
                .unwrap_or_default()
        ),
        (_, Some(RunStatus::Failed)) => format!(
            "The Google Drive import failed: {}. Fix the cause and plan again.",
            report.error.as_deref().unwrap_or("unknown error")
        ),
        (_, Some(RunStatus::Dismissed)) => "The Google Drive import was cancelled.".into(),
        (_, None) => "No Google Drive plan yet. Use action plan.".into(),
    }
}

#[cfg(test)]
mod test;
