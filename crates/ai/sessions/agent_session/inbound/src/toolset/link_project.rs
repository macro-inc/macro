//! Link the calling session to the Macro project it works on.

use ai_toolset::{
    AsyncTool, RequestContext, ServiceContext, ToolAnnotated, ToolAnnotations, ToolCallError,
    ToolResult,
};
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

use super::SessionToolContext;
use agent_session_core::session_project::LinkedProject;

/// Link the calling session to a project.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "link_project",
    description = "Link this session to the Macro project it works on, replacing any earlier project link. The session's task link is unchanged. Returns the project's id, name, link, and the mention chip to paste when naming the project."
)]
pub struct LinkProject {
    /// The project to link.
    #[schemars(
        description = "Macro project id, or project link, e.g. https://macro.com/app/initiative/<id>"
    )]
    pub project: String,
}

impl ToolAnnotated for LinkProject {
    const ANNOTATIONS: ToolAnnotations =
        ToolAnnotations::destructive("Link project").with_idempotent();
}

#[async_trait]
impl AsyncTool<SessionToolContext> for LinkProject {
    type Output = LinkedProject;

    #[tracing::instrument(skip_all, err)]
    async fn call(
        &self,
        context: ServiceContext<SessionToolContext>,
        request: RequestContext,
    ) -> ToolResult<LinkedProject> {
        context
            .projects
            .link_project(context.session, &request.user_id, &self.project)
            .await
            .map_err(|error| ToolCallError {
                description: error.to_string(),
                internal_error: error.into(),
            })
    }
}
