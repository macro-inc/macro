//! The code-mode tools of a [`CodeModeKind::Permissions`] turn: an
//! `ExecuteCode` that takes `{sdk, module?}`, gated by the agent's
//! permissions, beside the same discovery tools. The language's own docs
//! come from the language part; these texts change main's as little as the
//! new input needs.

use super::{
    CodeModeToolContext, DescribeCodeTools, NEVER_GUESS, PROGRAM, RUNTIME, ReadCodeDocs,
    SESSION_CHECK_BACK, SESSION_PRESENT, default_timeout, tool_error,
};
use crate::domain::{
    CodeModeKind, ExecutionId, ExecutionReceipt, PERMISSIONS_ONLY_PROGRAM, Program, ProgramRequest,
    SdkProgram, TYPESCRIPT_ONLY_PROGRAM,
};
use ai_toolset::{
    AsyncTool, AsyncToolCollection, RequestContext, ServiceContext, ToolAnnotated, ToolAnnotations,
    ToolResult,
};
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;

/// What a permissions program is and how the gate treats it.
const EXECUTE_CODE: &str = include_str!("permissions/execute_code.md");

/// What a [`CodeModeKind::Permissions`] turn's system prompt adds to the
/// code-mode prompt. The language part replaces it with the language docs.
pub const PERMISSIONS_PROMPT: &str = include_str!("permissions/prompt.md");

/// A permissions turn's code-mode tools.
pub fn toolset() -> AsyncToolCollection<CodeModeToolContext> {
    AsyncToolCollection::new()
        .add_tool::<PermissionsExecuteCode, CodeModeToolContext>()
        .add_tool::<DescribeCodeTools, CodeModeToolContext>()
        .add_tool::<ReadCodeDocs, CodeModeToolContext>()
}

/// Run an SDK program, checked against the agent's permissions first.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "ExecuteCode",
    description = format!(
        "{EXECUTE_CODE}\n{NEVER_GUESS}\n{} {SESSION_CHECK_BACK}\n{PROGRAM}\n{RUNTIME}\nPresentView schema; execution.views.present(view) takes its view property:\n{}\n",
        SESSION_PRESENT.trim_end(),
        dynamic_ui::present_view_schema(),
    )
)]
pub struct PermissionsExecuteCode {
    /// Optional caller-chosen ID, as on the TypeScript `ExecuteCode`.
    #[serde(default)]
    #[schemars(
        description = "Optional; usually omit it. The server assigns an ID and the receipt reports it as executionId. Pass a new random UUID only when a repeated write would be harmful: if the reply is lost, resending the same execution_id with identical sdk and module returns the saved receipt instead of running again. Never use an example or placeholder UUID or an ID from another session; an ID already taken runs under a new ID."
    )]
    pub execution_id: Option<ExecutionId>,
    /// Whose account authenticates every SDK operation in this execution: the role "requester" or "owner", never a person's id. Prefer requester.
    pub acting_as: ai_toolset::actor::ToolActor,
    /// Copy the current server-issued turn_id from the prompt's execution context.
    /// Never reuse an ID from another turn or discover a replacement for a stale call.
    pub turn_id: macro_uuid::Uuid,
    /// The program in Macro's SDK language.
    #[schemars(
        description = "The program in Macro's SDK language, at most 64 KiB: a module whose one export is async function main({macro, session, execution, module}: CodeContext), returning {data: ...}. Code mode reads the SDK methods it may call and checks them against this agent's permissions before it runs."
    )]
    pub sdk: String,
    /// Plain TypeScript the program calls.
    #[serde(default)]
    #[schemars(
        description = "Optional plain TypeScript module, at most 64 KiB, exporting functions the program calls as await module.<name>(...) with plain data. It has no Macro access, no credentials and no SDK."
    )]
    pub module: Option<String>,
    /// Deadline including queueing and API calls.
    #[serde(default = "default_timeout")]
    #[schemars(
        description = "Total deadline in milliseconds, from 1 to 30000; defaults to 30000."
    )]
    pub timeout_ms: u64,
}

impl ToolAnnotated for PermissionsExecuteCode {
    const ANNOTATIONS: ToolAnnotations =
        ToolAnnotations::destructive("Execute code").with_open_world();
}

#[async_trait]
impl AsyncTool<CodeModeToolContext> for PermissionsExecuteCode {
    type Output = ExecutionReceipt;

    async fn call(
        &self,
        context: ServiceContext<CodeModeToolContext>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        context
            .service
            .execute(
                &context.session,
                self.execution_id.unwrap_or_else(ExecutionId::mint),
                self.acting_as,
                self.turn_id,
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

/// The fix-it message for an `ExecuteCode` call written for the other kind
/// than the turn's, read from its arguments before they are decoded; `None`
/// when they fit the turn. Nothing is recorded for a refused call.
pub fn refuse_other_shape(
    kind: CodeModeKind,
    arguments: &serde_json::Map<String, serde_json::Value>,
) -> Option<&'static str> {
    match kind {
        CodeModeKind::TypeScript
            if arguments.contains_key("sdk") || arguments.contains_key("module") =>
        {
            Some(TYPESCRIPT_ONLY_PROGRAM)
        }
        CodeModeKind::Permissions
            if arguments.contains_key("source") || arguments.contains_key("revise") =>
        {
            Some(PERMISSIONS_ONLY_PROGRAM)
        }
        _ => None,
    }
}

#[cfg(test)]
mod test;
