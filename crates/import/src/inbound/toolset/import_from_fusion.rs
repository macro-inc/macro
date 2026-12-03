//! The Autodesk Fusion import tool.
use super::{
    FAILED_NEXT, ImportToolContext, NotionImportAction, failure_reason, import_error, tool_error,
};
use crate::domain::{
    models::{ImportSource, NotionImportReport, NotionSharing, RunStatus},
    ports::ImportError,
    service::WorkspaceImporter,
};
use ai_toolset::{
    AsyncTool, RequestContext, ServiceContext, ToolAnnotated, ToolAnnotations, ToolResult,
};
use async_trait::async_trait;
use import_fusion::domain::FusionError;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Plan, inspect or cancel a read-only Autodesk Fusion import.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(
    title = "ImportFromFusion",
    description = "Import Autodesk Fusion into Macro: every hub, project and folder becomes a Macro folder, and each file's latest version becomes a file document in its folder (Fusion designs, STEP, IGES, PDFs and any other file type Macro can open; drawings and other files Macro can't open are left in Fusion and listed as skipped). Plan reads through the user's connected Autodesk account; nothing is written to Autodesk. First plan without sharing unless the user already chose. If sharing is required, ask whether to share the import with their team or keep it personal; it applies to the whole import. Users without a team get a personal import. Present the plan immediately with PresentReview kind import, drafts [{source: fusion}], even while it is running. Do not poll status or recreate files with other tools. Nothing is written until approval. Once the plan is ready, ask Should I kick it off? If the user says yes, approve it with DecideReview (a submit decision) using the review id. While it is still being planned, do not ask or approve: the user approves it on the card once it is ready. Status reports progress; cancel stops this import and keeps files already copied."
)]
pub struct ImportFromFusion {
    /// Plan, status or cancel.
    pub action: NotionImportAction,
    /// The user's visibility choice for the whole import: team or personal.
    /// Ask if required.
    #[serde(default)]
    pub sharing: Option<NotionSharing>,
}

/// Where a Fusion import stands and what the agent should do next.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FusionImportResponse {
    /// Ledger report: folders are counted in `projects`, files in `pages`,
    /// files to copy in `documents`, and left-out files and folders in
    /// `skip`.
    pub report: NotionImportReport,
    /// Guidance on presenting or approving the current plan.
    pub message: String,
}

impl ToolAnnotated for ImportFromFusion {
    const ANNOTATIONS: ToolAnnotations =
        ToolAnnotations::additive("Import from Autodesk Fusion").with_open_world();
}

#[async_trait]
impl<T: WorkspaceImporter> AsyncTool<ImportToolContext<T>> for ImportFromFusion {
    type Output = FusionImportResponse;

    #[tracing::instrument(skip_all, fields(action = ?self.action), err)]
    async fn call(
        &self,
        context: ServiceContext<ImportToolContext<T>>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        let service = context.require_service()?;
        let user = &request.user_id;
        let source = ImportSource::Fusion;
        let report = match self.action {
            NotionImportAction::Plan => {
                service
                    .prepare_workspace_import(user, source, self.sharing, Duration::from_secs(5))
                    .await
            }
            NotionImportAction::Status => service.workspace_import_report(user, source).await,
            NotionImportAction::Cancel => match service.cancel_workspace_import(user, source).await {
                Ok(_) => service.workspace_import_report(user, source).await,
                Err(error) => Err(error),
            },
        }
        .map_err(|error| match error {
            ImportError::NotionSharingRequired => tool_error(
                "The user is on a team. Ask whether to share the Fusion import with their team or keep it personal, then plan with their answer.".into(),
                error,
            ),
            ImportError::Fusion(FusionError::NotConnected) => tool_error(
                "Autodesk is not connected. Ask the user to connect Autodesk Fusion, then plan again.".into(),
                error,
            ),
            ImportError::Fusion(FusionError::NeedsReauth) => tool_error(
                "The Autodesk connection must be signed in to again. Ask the user to reconnect Autodesk Fusion, then plan again.".into(),
                error,
            ),
            other => import_error("Autodesk Fusion import failed", other),
        })?;
        let message = message(self.action, &report);
        // The agent reads why from `error_kind` and the message; the run's
        // report text is for the owner's card.
        let report = NotionImportReport {
            error: None,
            ..report
        };
        Ok(FusionImportResponse { report, message })
    }
}

fn message(action: NotionImportAction, report: &NotionImportReport) -> String {
    let present = "PresentReview (kind \"import\", title \"Import from Autodesk Fusion\", drafts [{\"source\":\"fusion\"}])";
    let visibility = if report.on_team {
        "The whole import is shared with the team or kept personal, as planned."
    } else {
        "The user is not on a team: everything is personal; do not offer team sharing."
    };
    match (action, report.status) {
        (NotionImportAction::Cancel, _) => format!(
            "The Autodesk Fusion import is stopped. {} folders and files already copied stay in Macro.",
            report.imported
        ),
        (_, Some(RunStatus::Running)) => format!(
            "Reading Autodesk Fusion in the background. {visibility} Present the review now with {present}; it fills in as planning runs, and the user can approve it on the card once it is ready. Do not wait or poll status. Do not offer to start it once it is ready, and do not call DecideReview while it is still being planned: a yes now cannot approve a plan that does not exist yet, and nothing acts on it later. If they ask you to start it before it is ready, tell them it is still being planned and that they approve it on the card, or ask you again, once it is ready."
        ),
        // A plan again after an import: what the user already imported is
        // never planned twice, so an empty plan is most often that.
        (_, Some(RunStatus::Ready)) if report.projects == 0 && report.pages == 0 => {
            "Nothing new to import from Autodesk Fusion: the plan is empty. Folders and files the user already imported from Fusion are never planned again, so if they imported before, tell them everything is already in Macro. Only if they never imported from Fusion does it mean their Autodesk account holds no file Macro can open. Do not tell them to check their connection, do not present a review, and do not ask to kick it off: there is nothing to write.".into()
        }
        (_, Some(RunStatus::Ready)) => format!(
            "The Autodesk Fusion plan has {} folders and {} files: {} files to copy; {} files and folders left in Fusion (each with its reason), {} already in Macro. {visibility} Present it with {present} if not presented yet. Nothing is written until approval. Ask \"Should I kick it off?\"; if they say yes, approve it with DecideReview (a submit decision).",
            report.projects, report.pages, report.documents, report.skip, report.already_in_macro
        ),
        (_, Some(RunStatus::Importing)) => format!(
            "Importing Autodesk Fusion: {} copied, {} being written, {} waiting on teammates. The presenting session receives review.settled when it ends.",
            report.imported, report.writing, report.waiting_on_teammates
        ),
        (_, Some(RunStatus::Completed)) => format!(
            "The Autodesk Fusion import finished: {} folders and files copied; {} failed.{}",
            report.imported,
            report.failure_count,
            report
                .error
                .as_ref()
                .map(|error| format!(" {error}"))
                .unwrap_or_default()
        ),
        (_, Some(RunStatus::Failed)) => format!(
            "The Autodesk Fusion import failed: {}. {FAILED_NEXT}",
            failure_reason(ImportSource::Fusion, report.error_kind)
        ),
        (_, Some(RunStatus::Dismissed)) => "The Autodesk Fusion import was cancelled.".into(),
        (_, None) => "No Autodesk Fusion plan yet. Use action plan.".into(),
    }
}

#[cfg(test)]
mod test;
