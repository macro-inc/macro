//! The public MCP's code-mode tools for a run attributed to a managed
//! session whose turn has agent permissions on: an `ExecuteCode` that takes
//! `{sdk, module?}`, gated like the session's own, beside the same discovery
//! tools. Clients with no session never see it.

use super::permissions::{LanguageDescribeCodeTools, PROGRAM, RUNTIME};
use super::{NEVER_GUESS, ReadCodeDocs, UserCodeModeToolContext, default_timeout, tool_error};
use agent_code_mode_core::{
    CodeModeKind, Program, ProgramRequest, SdkProgram, UserExecutionReceipt,
};
use ai_toolset::{
    AsyncTool, AsyncToolCollection, RequestContext, ServiceContext, ToolAnnotated, ToolAnnotations,
    ToolResult,
};
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

#[cfg(test)]
mod test;

/// The code-mode tools of a public-MCP run of `kind`.
pub fn user_session_toolset(kind: CodeModeKind) -> AsyncToolCollection<UserCodeModeToolContext> {
    match kind {
        CodeModeKind::TypeScript => super::user_toolset(),
        CodeModeKind::Permissions => AsyncToolCollection::new()
            .add_tool::<UserPermissionsExecuteCode, UserCodeModeToolContext>()
            .add_tool::<LanguageDescribeCodeTools, UserCodeModeToolContext>()
            .add_tool::<ReadCodeDocs, UserCodeModeToolContext>(),
    }
}

/// Run an SDK program as the signed-in user, checked against the agent's
/// permissions first.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "ExecuteCode",
    description = format!(
        "{}\n{NEVER_GUESS}\n{PROGRAM}\n{RUNTIME}",
        include_str!("user/permissions_execute_code.md"),
    )
)]
pub struct UserPermissionsExecuteCode {
    /// The program in Macro's SDK language.
    #[schemars(
        description = "The program in Macro's SDK language, at most 64 KiB: a module whose one export is async function main({macro, module}: CodeContext), returning {data: ...}. Code mode reads the SDK methods it may call and checks them against this agent's permissions before it runs."
    )]
    pub sdk: String,
    /// Plain TypeScript the program calls.
    #[serde(default)]
    #[schemars(
        description = "Optional plain TypeScript module, at most 64 KiB, exporting functions the program calls as await module.<name>(...) with plain data. It has no Macro access, no credentials and no SDK."
    )]
    pub module: Option<String>,
    /// Deadline for the run, from when it starts.
    #[serde(default = "default_timeout")]
    #[schemars(
        description = "Run deadline in milliseconds, from 1 to 30000; defaults to 30000. Waiting for an approval doesn't count."
    )]
    pub timeout_ms: u64,
}

impl ToolAnnotated for UserPermissionsExecuteCode {
    const ANNOTATIONS: ToolAnnotations =
        ToolAnnotations::destructive("Execute code").with_open_world();
}

#[async_trait]
impl AsyncTool<UserCodeModeToolContext> for UserPermissionsExecuteCode {
    type Output = UserExecutionReceipt;

    async fn call(
        &self,
        context: ServiceContext<UserCodeModeToolContext>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        context
            .service
            .execute(
                &request.user_id,
                &context.caller,
                context.session,
                ProgramRequest {
                    program: Program::Sdk(SdkProgram {
                        sdk: self.sdk.clone(),
                        module: self.module.clone(),
                    }),
                    timeout_ms: self.timeout_ms,
                },
                request.cancel,
            )
            .await
            .map_err(tool_error)
    }
}
