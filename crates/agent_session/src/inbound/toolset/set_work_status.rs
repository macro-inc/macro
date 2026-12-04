//! Report where the calling session's requested work stands.

use ai_toolset::{
    AsyncTool, RequestContext, ServiceContext, ToolAnnotated, ToolAnnotations, ToolCallError,
    ToolResult,
};
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::SessionToolContext;
use crate::domain::session_status::{WorkStatus, WorkStatusReport};

/// Report the calling session's work status.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "set_work_status",
    description = "Report where the work you were asked to do stands, so people can tell a finished reply from finished work. Each call adds a status; the latest one is what people see. working: you are doing the requested work; report it when you start, and again whenever you pick the work back up. needs_you: you cannot go on without the person (a decision, access, a credential, or a review only they can give); also ask for it in your reply. done: everything asked is finished and you have checked that it works (tests pass, the pull request is open and its checks are green, the change shows where it should). Ending your turn is not done: while work you started is still running (a build, CI, a helper agent), stay at working."
)]
pub struct SetWorkStatus {
    /// Where the requested work stands.
    #[schemars(description = "working, needs_you or done")]
    pub status: WorkStatus,
}

impl ToolAnnotated for SetWorkStatus {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::additive("Set work status");
}

#[async_trait]
impl AsyncTool<SessionToolContext> for SetWorkStatus {
    type Output = WorkStatusReport;

    #[tracing::instrument(skip_all, err)]
    async fn call(
        &self,
        context: ServiceContext<SessionToolContext>,
        _request: RequestContext,
    ) -> ToolResult<WorkStatusReport> {
        // The session is the one the request's credential belongs to; the arguments can't name
        // another.
        context
            .work_status
            .append_status(context.session, self.status)
            .await
            .map_err(|error| ToolCallError {
                description: error.to_string(),
                internal_error: error.into(),
            })
    }
}
