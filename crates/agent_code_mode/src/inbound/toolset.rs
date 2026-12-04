//! SDK discovery and one awaited code execution exposed as ordinary tools.
use crate::domain::{
    CodeModeError, CodeModeKind, ExecutionId, ExecutionReceipt, Program, ProgramRequest, Revision,
    SessionCodeMode, SymbolReferences, TaskDocumentation, UserCodeMode, UserExecutionReceipt,
    documentation_for_task, read_symbols, with_attached_skill,
};
use agent_session::domain::model::AgentSession;
use ai_toolset::{
    AsyncTool, AsyncToolCollection, RequestContext, ServiceContext, ToolAnnotated, ToolAnnotations,
    ToolCallError, ToolResult,
};
use async_trait::async_trait;
use code_execution::domain::Language;
use cognition::domain::Cognition;
use macro_user_id::user_id::MacroUserIdStr;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

#[cfg(test)]
mod test;

mod dialect;
pub use dialect::{
    DescribeDialect, DialectDescription, DialectGuide, DialectGuidePage, DialectGuides,
    ReadDialectDocs,
};

/// Session facts supplied by the authenticated MCP adapter.
#[derive(Clone)]
pub struct CodeModeToolContext {
    /// Code-mode use cases.
    pub service: Arc<dyn SessionCodeMode>,
    /// The session authenticated by the request's bearer credential.
    pub session: AgentSession,
    /// Jev, for selecting documentation by task; absent falls back to the catalog.
    pub cognition: Option<Arc<dyn Cognition>>,
    /// The code-mode kind of the session's current turn
    /// ([`CodeModeKinds`](crate::domain::CodeModeKinds)), resolved once by
    /// the adapter; the tools read it instead of the flag.
    pub kind: CodeModeKind,
}

/// Tools advertised only when a runner is configured.
pub fn toolset() -> AsyncToolCollection<CodeModeToolContext> {
    AsyncToolCollection::new()
        .add_tool::<ExecuteCode, CodeModeToolContext>()
        .add_tool::<DescribeCodeTools, CodeModeToolContext>()
        .add_tool::<ReadCodeDocs, CodeModeToolContext>()
}

/// [`toolset`] for a turn of [`CodeModeKind::Dialect`], whose programs the
/// agent's permissions always gate: its `ExecuteCode` says how.
///
/// Its `DescribeCodeTools` and `ReadCodeDocs` serve the dialect's guides
/// ([`DescribeDialect`], [`ReadDialectDocs`]), never the TypeScript SDK's.
pub fn toolset_with_js_tools() -> AsyncToolCollection<CodeModeToolContext> {
    AsyncToolCollection::new()
        .add_tool::<ExecuteCodeWithJsTools, CodeModeToolContext>()
        .add_tool::<DescribeDialect, CodeModeToolContext>()
        .add_tool::<ReadDialectDocs, CodeModeToolContext>()
}

/// The code-mode tools of a turn of `kind`.
pub fn session_toolset(kind: CodeModeKind) -> AsyncToolCollection<CodeModeToolContext> {
    match kind {
        CodeModeKind::TypeScript => toolset(),
        CodeModeKind::Dialect => toolset_with_js_tools(),
    }
}

/// Facts supplied by an adapter that authenticated a user, not a session.
#[derive(Clone)]
pub struct UserCodeModeToolContext {
    /// User-scoped execution.
    pub service: Arc<dyn UserCodeMode>,
    /// Jev, for selecting documentation by task; absent falls back to the catalog.
    pub cognition: Option<Arc<dyn Cognition>>,
    /// Who the authenticated request came from; the adapter builds a context
    /// per call, so there is no default.
    pub caller: ai_toolset::ToolCaller,
    /// Session provenance verified by the managed MCP bearer middleware.
    pub session: Option<uuid::Uuid>,
}

/// Code mode for clients outside agent sessions, such as the public MCP.
pub fn user_toolset() -> AsyncToolCollection<UserCodeModeToolContext> {
    AsyncToolCollection::new()
        .add_tool::<UserExecuteCode, UserCodeModeToolContext>()
        .add_tool::<DescribeCodeTools, UserCodeModeToolContext>()
        .add_tool::<ReadCodeDocs, UserCodeModeToolContext>()
}

/// Who discovery is written for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CodeHost {
    /// Agent sessions, with review stacks and per-turn documentation.
    Session,
    /// A signed-in user outside any session.
    User,
}

/// What a session program is and how to read the SDK before writing one.
const SESSION_EXECUTE_CODE: &str = include_str!("toolset/session/execute_code.md");
/// Reviews and views: how a program shows the person what it drafted, made
/// or found.
const SESSION_PRESENT: &str = include_str!("toolset/session/present.md");
/// Checking back later without waiting in a program.
const SESSION_CHECK_BACK: &str = include_str!("toolset/session/check_back.md");
/// Read the SDK instead of guessing it; both hosts' ExecuteCode carry it.
const NEVER_GUESS: &str = include_str!("toolset/shared/never_guess.md");
const PROGRAM: &str = include_str!("toolset/shared/program.md");
const RUNTIME: &str = include_str!("toolset/shared/runtime.md");

/// The running-code text's sentence on a program's `reviews` result.
const REVIEWS_RESULT: &str = " Optional reviews: [{kind: \"email\" | \"calendar\", id: \"...\"}] defaults to an empty list when omitted.";

/// `ExecuteCode`'s description for a session nobody watches, such as a
/// routine draft: no reviews or views to present, so neither their guidance,
/// the `reviews` result, nor the PresentView schema, which is most of the
/// full description.
pub fn unseen_execute_code_description() -> String {
    let running = SESSION_EXECUTE_CODE.replacen(REVIEWS_RESULT, "", 1);
    format!("{running}\n{NEVER_GUESS}\n{SESSION_CHECK_BACK}\n{PROGRAM}\n{RUNTIME}")
}

/// Execute a type-checked TypeScript module with the real Macro SDK.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "ExecuteCode",
    description = format!(
        "{SESSION_EXECUTE_CODE}\n{NEVER_GUESS}\n{} {SESSION_CHECK_BACK}\n{PROGRAM}\n{RUNTIME}\nPresentView schema; execution.views.present(view) takes its view property:\n{}\n",
        SESSION_PRESENT.trim_end(),
        dynamic_ui::present_view_schema(),
    )
)]
pub struct ExecuteCode {
    /// Optional caller-chosen ID, recorded in the tool input so a call whose
    /// reply was lost can be retried without running twice. When absent, the
    /// server assigns one; the receipt always reports the ID used.
    #[serde(default)]
    #[schemars(
        description = "Optional; usually omit it. The server assigns an ID and the receipt reports it as executionId. Pass a new random UUID only when a repeated write would be harmful: if the reply is lost, resending the same execution_id with identical source returns the saved receipt instead of running again. Never use an example or placeholder UUID or an ID from another session; an ID already taken runs under a new ID."
    )]
    pub execution_id: Option<ExecutionId>,
    /// Whose account authenticates every SDK operation in this execution: the role "requester" or "owner", never a person's id. Prefer requester.
    pub acting_as: ai_toolset::actor::ToolActor,
    /// Copy the current server-issued turn_id from the prompt's execution context.
    /// Never reuse an ID from another turn or discover a replacement for a stale call.
    pub turn_id: macro_uuid::Uuid,
    /// A TypeScript ES module, with imports and an exported async main function.
    #[serde(default)]
    #[schemars(
        description = "TypeScript module, at most 64 KiB, type-checked against the SDK before it runs. Import { Macro } from '@macro-inc/sdk' and Handlebars from 'handlebars'. Export async function main({token, hosts, webAppUrl}: CodeContext) { const macro = new Macro({token, hosts, webAppUrl}); return {data: ...}; }. The optional reviews array defaults to empty. Dependencies are preinstalled; no package downloads. The token, hosts and webAppUrl are supplied by the runner; never return or log the token. Omit it when you send revise."
    )]
    pub source: Option<String>,
    /// Edits to an earlier execution's module, in place of `source`.
    #[serde(default)]
    #[schemars(
        description = "Instead of source: run the module an earlier ExecuteCode of this session ran (execution_id is the executionId it reported, whether it succeeded, failed or never type-checked), changed by edits. Each edit's old_text must occur exactly once in that module. Use it to fix or change a program, so a small fix never resends a long one."
    )]
    pub revise: Option<Revision>,
    /// Deadline including queueing and API calls.
    #[serde(default = "default_timeout")]
    #[schemars(
        description = "Total deadline in milliseconds, from 1 to 30000; defaults to 30000."
    )]
    pub timeout_ms: u64,
}

fn default_timeout() -> u64 {
    30_000
}

impl ExecuteCode {
    /// The module this call names: a whole one, or edits to an earlier one.
    fn program(&self) -> Result<Program, CodeModeError> {
        program(&self.source, &self.revise)
    }
}

/// The module an ExecuteCode call names: exactly one of a whole `source` or
/// a `revise` of an earlier execution's module.
fn program(source: &Option<String>, revise: &Option<Revision>) -> Result<Program, CodeModeError> {
    match (source, revise) {
        (Some(source), None) => Ok(Program::Source(source.clone())),
        (None, Some(revision)) => Ok(Program::Revision(revision.clone())),
        _ => Err(CodeModeError::Invalid(
            "Send exactly one of source, a whole program, or revise, edits to an earlier execution's program; nothing ran.".into(),
        )),
    }
}

impl ToolAnnotated for ExecuteCode {
    const ANNOTATIONS: ToolAnnotations =
        ToolAnnotations::destructive("Execute code").with_open_world();
}

#[async_trait]
impl AsyncTool<CodeModeToolContext> for ExecuteCode {
    type Output = ExecutionReceipt;

    async fn call(
        &self,
        context: ServiceContext<CodeModeToolContext>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        execute_in_session(
            &context,
            request,
            self.execution_id,
            self.acting_as,
            self.turn_id,
            ProgramRequest {
                program: self.program().map_err(tool_error)?,
                timeout_ms: self.timeout_ms,
                language: Language::Javascript,
                module: None,
            },
        )
        .await
    }
}

async fn execute_in_session(
    context: &CodeModeToolContext,
    request: RequestContext,
    execution_id: Option<ExecutionId>,
    acting_as: ai_toolset::actor::ToolActor,
    turn_id: macro_uuid::Uuid,
    program: ProgramRequest,
) -> ToolResult<ExecutionReceipt> {
    context
        .service
        .execute(
            &context.session,
            execution_id.unwrap_or_else(ExecutionId::mint),
            acting_as,
            turn_id,
            program,
            request.cancel,
        )
        .await
        .map_err(tool_error)
}

/// `ExecuteCode` in a [`CodeModeKind::Dialect`] turn: the program (`source`)
/// is always a JS tools program, analyzed and gated by the agent's
/// permissions; an optional TypeScript `module` computes beside it with no
/// network, SDK or token. It has no `language`: the agent never chooses
/// whether its permissions apply. Nothing in its text teaches the
/// TypeScript SDK.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "ExecuteCode",
    description = format!(
        "{}\n{}\nPresentView schema; tools.agent_harness.present_session_view takes it as body.view:\n{}\n",
        include_str!("toolset/session/js_tools.md"),
        include_str!("toolset/session/js_tools_permissions.md").trim_end(),
        dialect_view_schema(),
    )
)]
pub struct ExecuteCodeWithJsTools {
    /// As [`ExecuteCode::execution_id`].
    #[serde(default)]
    #[schemars(
        description = "Optional; usually omit it. The server assigns an ID and the receipt reports it as executionId. Pass a new random UUID only when a repeated write would be harmful: if the reply is lost, resending the same execution_id with identical source and module returns the saved receipt instead of running again. Never use an example or placeholder UUID or an ID from another session; an ID already taken runs under a new ID."
    )]
    pub execution_id: Option<ExecutionId>,
    /// Choose whose account authenticates every operation in this execution.
    pub acting_as: ai_toolset::actor::ToolActor,
    /// Copy the current server-issued turn_id from the prompt's execution context.
    /// Never reuse an ID from another turn or discover a replacement for a stale call.
    pub turn_id: macro_uuid::Uuid,
    /// A JavaScript tools program.
    #[schemars(
        description = "The program, at most 64 KiB: plain JavaScript run as one script that reaches Macro only through await tools.<service>.<operation>({path, query, body}) and returns its result, as the description shows. Every operation it names is checked against this agent's permissions before it runs."
    )]
    pub source: String,
    /// TypeScript the program reads with `get` and `call`.
    #[serde(default)]
    #[schemars(
        description = "Optional TypeScript module, at most 64 KiB, type-checked before anything runs, with no network and no Macro access, for this run only. Export values and functions with export const and export function; source reads one with await get(\"name\") and calls one with await call(\"name\", ...args). It may import Handlebars from \"handlebars\". Omit it when the program needs no computation or library."
    )]
    pub module: Option<String>,
    /// Deadline including queueing and API calls.
    #[serde(default = "default_timeout")]
    #[schemars(
        description = "Total deadline in milliseconds, from 1 to 30000; defaults to 30000."
    )]
    pub timeout_ms: u64,
}

/// The PresentView schema in the dialect's terms: the SDK calls its
/// guidance names become the operations that do the same.
fn dialect_view_schema() -> String {
    dynamic_ui::present_view_schema()
        .replace(
            "`await execution.views.present(view)`",
            "`await tools.agent_harness.present_session_view` with `view` in its body",
        )
        .replace(
            "macro.agentSessions.updates()",
            "tools.agent_harness.list_agent_session_updates",
        )
        .replace(
            "give the table's or view's webUrl() in the lead-in",
            "link the table or view in the lead-in",
        )
}

impl ToolAnnotated for ExecuteCodeWithJsTools {
    const ANNOTATIONS: ToolAnnotations = ExecuteCode::ANNOTATIONS;
}

#[async_trait]
impl AsyncTool<CodeModeToolContext> for ExecuteCodeWithJsTools {
    type Output = ExecutionReceipt;

    async fn call(
        &self,
        context: ServiceContext<CodeModeToolContext>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        execute_in_session(
            &context,
            request,
            self.execution_id,
            self.acting_as,
            self.turn_id,
            ProgramRequest {
                program: Program::Source(self.source.clone()),
                timeout_ms: self.timeout_ms,
                language: Language::JsTools,
                module: self.module.clone(),
            },
        )
        .await
    }
}

/// Execute a type-checked TypeScript module with the real Macro SDK as the signed-in user.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "ExecuteCode",
    description = concat!(
        include_str!("toolset/user/execute_code.md"),
        "\n",
        include_str!("toolset/shared/never_guess.md"),
        "\n",
        include_str!("toolset/shared/program.md"),
        "\n",
        include_str!("toolset/shared/runtime.md")
    )
)]
pub struct UserExecuteCode {
    /// A TypeScript ES module, with imports and an exported async main function.
    #[serde(default)]
    #[schemars(
        description = "TypeScript module, at most 64 KiB, type-checked against the SDK before it runs. Export async function main({macro}: CodeContext) { return {data: ...}; }. Optional imports: {Macro} from '@macro-inc/sdk' and Handlebars from 'handlebars'. Dependencies are preinstalled; no package downloads. Never return or log the token main receives. Omit it when you send revise."
    )]
    pub source: Option<String>,
    /// Edits to an earlier execution's module, in place of `source`.
    #[serde(default)]
    #[schemars(
        description = "Instead of source: run the module an earlier ExecuteCode call of yours ran in the last day (execution_id is the executionId it reported, whether it succeeded, failed or never type-checked), changed by edits. Each edit's old_text must occur exactly once in that module. Use it to fix or change a program, so a small fix never resends a long one."
    )]
    pub revise: Option<Revision>,
    /// Deadline including queueing and API calls.
    #[serde(default = "default_timeout")]
    #[schemars(
        description = "Total deadline in milliseconds, from 1 to 30000; defaults to 30000."
    )]
    pub timeout_ms: u64,
}

impl ToolAnnotated for UserExecuteCode {
    const ANNOTATIONS: ToolAnnotations =
        ToolAnnotations::destructive("Execute code").with_open_world();
}

#[async_trait]
impl AsyncTool<UserCodeModeToolContext> for UserExecuteCode {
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
                    program: program(&self.source, &self.revise).map_err(tool_error)?,
                    timeout_ms: self.timeout_ms,
                    language: Language::Javascript,
                    module: None,
                },
                request.cancel,
            )
            .await
            .map_err(tool_error)
    }
}

/// Discover the public SDK entity catalog and method declarations.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "DescribeCodeTools",
    description = "Find Macro SDK methods for ExecuteCode. Before writing a program, pass task, a short description of what the program must do, to receive the index of every relevant SDK entity in one call; skip it only when the indexes you need are already in context. An index lists each class, method and type by symbol with its signature; read the symbols you need with ReadCodeDocs. Never guess a method, its arguments or its result's fields. Request up to five entity names together for their indexes, e.g. entities omitted for size. Request topics for workflow guides. With no arguments, returns the compact entity catalog."
)]
pub struct DescribeCodeTools {
    /// What the next program must do; selects relevant references.
    #[serde(default)]
    #[schemars(
        description = "What the program you are about to write must do, in the user's terms, e.g. 'find unread emails from Acme this week and summarize them'. Returns the index of every relevant SDK entity."
    )]
    pub task: Option<String>,
    /// Entity names whose indexes to return; empty means list the catalog.
    #[serde(default)]
    #[schemars(
        description = "Up to five SDK entity names such as documents, email, ai, or core, for their indexes. Empty names, topics and task list the compact entity catalog."
    )]
    pub names: Vec<String>,
    /// Workflow guides to read directly, without starting a code execution.
    #[serde(default)]
    pub topics: Vec<CodeGuideTopic>,
}

/// Available SDK workflow guides.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CodeGuideTopic {
    /// Scoped searches and evidence collection.
    Search,
    /// AI generation and Jev classification.
    Ai,
    /// Local Handlebars rendering.
    Templates,
    /// Worked examples: check-then-create in one execution, email triage, extraction.
    Examples,
}

impl CodeGuideTopic {
    fn markdown(self) -> &'static str {
        match self {
            // The search guide is the `core` entity's `@agent` guidance.
            Self::Search => crate::domain::search_guide(),
            Self::Ai => include_str!("toolset/guides/ai.md"),
            Self::Templates => include_str!("toolset/guides/templates.md"),
            Self::Examples => include_str!("../../SKILL.md"),
        }
    }
}

/// One requested Markdown guide.
#[derive(Serialize, JsonSchema)]
pub struct CodeGuide {
    /// The requested topic.
    pub topic: CodeGuideTopic,
    /// Usage guidance and examples.
    pub markdown: String,
}

/// Runtime and discovery instructions beside selected entity declarations.
#[derive(Serialize, JsonSchema)]
pub struct CodeToolsDescription {
    /// References selected for the requested task.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_documentation: Option<TaskDocumentation>,
    /// SDK overview and how to request detailed guides.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sdk_guide: Option<String>,
    /// Requested workflow guides; empty unless topics were supplied.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<CodeGuide>,
    /// How to execute methods and interpret discovery results.
    pub instructions: String,
    /// SDK entities; indexes are omitted in the compact catalog.
    pub tools: Vec<CodeToolDescription>,
}

pub use crate::domain::{SdkDocumentation as CodeToolDescription, sdk_documentation};

impl ToolAnnotated for DescribeCodeTools {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Discover code tools");
}

#[async_trait]
impl AsyncTool<CodeModeToolContext> for DescribeCodeTools {
    type Output = CodeToolsDescription;

    async fn call(
        &self,
        context: ServiceContext<CodeModeToolContext>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        self.describe(
            CodeHost::Session,
            &request.user_id,
            context.cognition.as_ref(),
            &request.cancel,
        )
        .await
        .map_err(tool_error)
    }
}

#[async_trait]
impl AsyncTool<UserCodeModeToolContext> for DescribeCodeTools {
    type Output = CodeToolsDescription;

    async fn call(
        &self,
        context: ServiceContext<UserCodeModeToolContext>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        self.describe(
            CodeHost::User,
            &request.user_id,
            context.cognition.as_ref(),
            &request.cancel,
        )
        .await
        .map_err(tool_error)
    }
}

impl DescribeCodeTools {
    async fn describe(
        &self,
        host: CodeHost,
        user: &MacroUserIdStr<'static>,
        cognition: Option<&Arc<dyn Cognition>>,
        cancel: &CancellationToken,
    ) -> Result<CodeToolsDescription, CodeModeError> {
        if self.names.len() > 5 {
            return Err(CodeModeError::Invalid(
                "Request at most five SDK entities.".into(),
            ));
        }
        if self.topics.len() > 4 {
            return Err(CodeModeError::Invalid(
                "Request at most four guide topics.".into(),
            ));
        }
        if host == CodeHost::User
            && self
                .topics
                .iter()
                .any(|topic| matches!(topic, CodeGuideTopic::Templates | CodeGuideTopic::Examples))
        {
            return Err(CodeModeError::Invalid(
                "Only the search and ai guides are available here.".into(),
            ));
        }
        let task_documentation = match self.task.as_deref().map(str::trim) {
            Some(task) if !task.is_empty() => {
                Some(documentation_for_task(user, task, cognition, cancel).await)
            }
            _ => None,
        };
        let selected = task_documentation
            .as_ref()
            .is_some_and(|task| !task.entities.is_empty());
        let catalog = sdk_documentation();
        let tools = if !self.names.is_empty() {
            self.names
                .iter()
                .map(|name| {
                    catalog
                        .iter()
                        .find(|doc| &doc.name == name)
                        .map(with_attached_skill)
                        .ok_or_else(|| {
                            CodeModeError::Invalid(format!(
                                "Unknown SDK entity {name}; request the catalog first."
                            ))
                        })
                })
                .collect::<Result<Vec<_>, _>>()?
        } else if self.topics.is_empty() && !selected {
            catalog
                .iter()
                .map(|doc| CodeToolDescription {
                    index: None,
                    guide: None,
                    ..doc.clone()
                })
                .collect()
        } else {
            Vec::new()
        };
        let (overview, instructions) = match host {
            CodeHost::Session => (
                concat!(
                    include_str!("toolset/session/overview.md"),
                    include_str!("toolset/shared/entities.md")
                ),
                include_str!("toolset/session/discovery.md"),
            ),
            CodeHost::User => (
                concat!(
                    include_str!("toolset/user/overview.md"),
                    include_str!("toolset/shared/entities.md")
                ),
                include_str!("toolset/user/discovery.md"),
            ),
        };
        Ok(CodeToolsDescription {
            task_documentation,
            sdk_guide: Some(overview.into()),
            guides: self
                .topics
                .iter()
                .map(|topic| CodeGuide {
                    topic: *topic,
                    markdown: topic.markdown().into(),
                })
                .collect(),
            instructions: instructions.into(),
            tools,
        })
    }
}

/// Read the references of SDK symbols an entity index or reference names.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "ReadCodeDocs",
    description = "Read the Macro SDK reference for symbols named in an entity index or another reference: a class (Task), one of its methods (TaskNamespace.create) or a type (CreateReviewOptions). Request every symbol the next program needs together, up to ten. Each reference has the full signature, parameters, option fields and return type; read a result's type before using its fields. Symbols a reference names in backticks can be read the same way."
)]
pub struct ReadCodeDocs {
    /// Symbols exactly as an index or reference names them.
    #[schemars(
        description = "Up to ten symbols exactly as an index or reference names them, e.g. [\"TaskNamespace.create\", \"Task\"]."
    )]
    pub symbols: Vec<String>,
}

impl ReadCodeDocs {
    fn read(&self) -> Result<SymbolReferences, CodeModeError> {
        if self.symbols.is_empty() || self.symbols.len() > 10 {
            return Err(CodeModeError::Invalid(
                "Request between one and ten SDK symbols.".into(),
            ));
        }
        Ok(read_symbols(&self.symbols))
    }
}

impl ToolAnnotated for ReadCodeDocs {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Read SDK reference");
}

#[async_trait]
impl AsyncTool<CodeModeToolContext> for ReadCodeDocs {
    type Output = SymbolReferences;

    async fn call(
        &self,
        _context: ServiceContext<CodeModeToolContext>,
        _request: RequestContext,
    ) -> ToolResult<Self::Output> {
        self.read().map_err(tool_error)
    }
}

#[async_trait]
impl AsyncTool<UserCodeModeToolContext> for ReadCodeDocs {
    type Output = SymbolReferences;

    async fn call(
        &self,
        _context: ServiceContext<UserCodeModeToolContext>,
        _request: RequestContext,
    ) -> ToolResult<Self::Output> {
        self.read().map_err(tool_error)
    }
}

fn tool_error(error: CodeModeError) -> ToolCallError {
    ToolCallError {
        description: error.to_string(),
        internal_error: anyhow::Error::msg(error.to_string()),
    }
}
