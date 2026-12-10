//! The code-mode tools of a [`CodeModeKind::Permissions`] turn: an
//! `ExecuteCode` that takes `{sdk, module?}`, gated by the agent's
//! permissions, a `DescribeCodeTools` that teaches Macro's SDK language
//! (`permissions/guides/`) and the shared `ReadCodeDocs`. Every text here
//! is for flag-on turns only; a [`CodeModeKind::TypeScript`] turn keeps
//! main's texts byte for byte (`test/flag_off.rs` and the hosts' snapshots).
//!
//! Whole programs in the guides are fenced `typescript` and must be accepted
//! by the analyzer; module code is fenced `ts`.

use super::{
    CodeModeToolContext, CodeToolDescription, DescribeCodeTools, NEVER_GUESS, ReadCodeDocs,
    SESSION_CHECK_BACK, SESSION_PRESENT, default_timeout, entities, tool_error,
};
use agent_code_mode_core::{
    CodeModeError, CodeModeKind, ExecutionId, ExecutionReceipt, PERMISSIONS_ONLY_PROGRAM, Program,
    ProgramRequest, SdkProgram, TYPESCRIPT_ONLY_PROGRAM, TaskDocumentation, search_guide,
    with_attached_skill,
};
use ai_toolset::{
    AsyncTool, AsyncToolCollection, RequestContext, ServiceContext, ToolAnnotated, ToolAnnotations,
    ToolResult,
};
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// What a permissions program is, the language's rules, and how the gate
/// treats a program.
const EXECUTE_CODE: &str = include_str!("permissions/execute_code.md");
/// Main's `shared/program.md`, with the language's loops in place of
/// "ordinary TypeScript".
pub(super) const PROGRAM: &str = include_str!("permissions/program.md");
/// Main's `shared/runtime.md`, with the module's imports and network.
pub(super) const RUNTIME: &str = include_str!("permissions/runtime.md");
/// The SDK overview `DescribeCodeTools` returns.
const OVERVIEW: &str = include_str!("permissions/overview.md");
/// How to discover the SDK and the language's guides.
const DISCOVERY: &str = include_str!("permissions/discovery.md");
/// The overview for a public-MCP run, whose `main` receives only `macro`
/// and `module`, with no session journal.
const USER_OVERVIEW: &str = include_str!("permissions/user_overview.md");
/// Discovery for a public-MCP run.
const USER_DISCOVERY: &str = include_str!("permissions/user_discovery.md");
/// The search guide's program, in the language, for the one the SDK's
/// `search` guidance carries (it tests a field with `in`).
const SEARCH_EXAMPLE: &str = include_str!("permissions/guides/search_example.md");

/// What a [`CodeModeKind::Permissions`] turn's system prompt adds to the
/// code-mode prompt: the language in brief, where its guides are, and how
/// permissions treat a program. Hosts append it to main's prompt.
pub const PERMISSIONS_PROMPT: &str = include_str!("permissions/prompt.md");

/// A permissions turn's code-mode tools.
pub fn toolset() -> AsyncToolCollection<CodeModeToolContext> {
    AsyncToolCollection::new()
        .add_tool::<PermissionsExecuteCode, CodeModeToolContext>()
        .add_tool::<LanguageDescribeCodeTools, CodeModeToolContext>()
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
        description = "The program in Macro's SDK language (TypeScript with the rules in this description), at most 64 KiB: a module whose one export is async function main({macro, session, execution, module}: CodeContext), returning {data: ...}. Code mode analyzes the SDK methods it may call, checks them against this agent's permissions and type-checks it before it runs."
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

/// A guide `DescribeCodeTools` serves on a permissions turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LanguageTopic {
    /// Macro's SDK language: what is allowed and the rules that differ from
    /// ordinary TypeScript, with check-then-act in one program.
    Language,
    /// Reading a refused program's errors and fixing them.
    Errors,
    /// The optional module: libraries and templates, and what crosses.
    Module,
    /// Worked programs in the language.
    Examples,
    /// Scoped searches and evidence collection.
    Search,
    /// AI generation and Jev classification.
    Ai,
}

impl LanguageTopic {
    /// Every topic, in reading order.
    pub const ALL: [LanguageTopic; 6] = [
        Self::Language,
        Self::Errors,
        Self::Module,
        Self::Examples,
        Self::Search,
        Self::Ai,
    ];

    /// The guide's text.
    pub fn markdown(self) -> &'static str {
        match self {
            Self::Language => include_str!("permissions/guides/language.md"),
            Self::Errors => include_str!("permissions/guides/errors.md"),
            Self::Module => include_str!("permissions/guides/module.md"),
            Self::Examples => include_str!("permissions/guides/examples.md"),
            Self::Search => language_search_guide(),
            // Main's ai guide; its program is in the language already.
            Self::Ai => include_str!("guides/ai.md"),
        }
    }
}

/// The SDK's `search` guidance as a permissions turn reads it
/// ([`in_language`]).
fn language_search_guide() -> &'static str {
    static GUIDE: LazyLock<String> = LazyLock::new(|| in_language(search_guide()));
    &GUIDE
}

/// The whole program the SDK's `search` guidance carries, fences and
/// trailing newline included: it tests a field with `in`, which the language
/// leaves out.
fn search_program() -> Option<&'static str> {
    const FENCE: &str = "```typescript\n";
    let guide = search_guide();
    let start = guide.find(FENCE)?;
    let length = guide[start + FENCE.len()..].find("```")?;
    let end = start + FENCE.len() + length + "```".len();
    let end = guide[end..].strip_prefix('\n').map_or(end, |_| end + 1);
    Some(&guide[start..end])
}

/// Whether `line` imports types from the SDK, which a program in the
/// language never does: SDK names are ambient there.
fn imports_sdk_types(line: &str) -> bool {
    let line = line.trim();
    line.starts_with("import type ") && line.ends_with("from '@macro-inc/sdk';")
}

/// SDK guidance text (an entity's guide, its attached skill, or a prompt
/// that inlines them) as a permissions turn reads it: the `search` guide's
/// program in the language ([`SEARCH_EXAMPLE`]) and no `import type` of SDK
/// names. Hosts apply it to the guidance they put in a permissions turn's
/// prompt; text without either comes back unchanged.
pub fn in_language(text: &str) -> String {
    let text = match search_program() {
        Some(program) => text.replace(program, SEARCH_EXAMPLE),
        None => text.to_owned(),
    };
    if !text.lines().any(imports_sdk_types) {
        return text;
    }
    text.split_inclusive('\n')
        .filter(|line| !imports_sdk_types(line))
        .collect()
}

/// An entity as a permissions turn's discovery hands it out: with its guide
/// and attached skill, read [`in_language`].
fn language_entity(doc: &CodeToolDescription) -> CodeToolDescription {
    let mut doc = with_attached_skill(doc);
    doc.guide = doc.guide.as_deref().map(in_language);
    doc
}

/// One requested guide.
#[derive(Serialize, JsonSchema)]
pub struct LanguageGuide {
    /// The requested topic.
    pub topic: LanguageTopic,
    /// The guide.
    pub markdown: String,
}

/// What a permissions turn's `DescribeCodeTools` returns.
#[derive(Serialize, JsonSchema)]
pub struct LanguageToolsDescription {
    /// References selected for the requested task.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_documentation: Option<TaskDocumentation>,
    /// SDK and language overview, and how to request the guides.
    pub sdk_guide: String,
    /// Requested guides; empty unless topics were supplied.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<LanguageGuide>,
    /// How to discover the SDK and write a program.
    pub instructions: String,
    /// SDK entities; indexes are omitted in the compact catalog.
    pub tools: Vec<CodeToolDescription>,
}

/// Discover the SDK and Macro's SDK language on a permissions turn.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    title = "DescribeCodeTools",
    description = "Find Macro SDK methods for ExecuteCode and learn Macro's SDK language, the TypeScript subset ExecuteCode's sdk is written in. Before writing a program, pass task, a short description of what the program must do, to receive the index of every relevant SDK entity in one call; skip it only when the indexes you need are already in context. An index lists each class, method and type by symbol with its signature; read the symbols you need with ReadCodeDocs. Never guess a method, its arguments or its result's fields. Request up to five entity names together for their indexes. Request topics for guides: language (the rules), errors (fixing a refused program), module, examples, search and ai. With no arguments, returns the compact entity catalog."
)]
pub struct LanguageDescribeCodeTools {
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
    /// Guides to read directly, without starting a code execution.
    #[serde(default)]
    #[schemars(
        description = "Guides to return, e.g. [\"language\", \"examples\"]: language, errors, module, examples, search, ai."
    )]
    pub topics: Vec<LanguageTopic>,
}

impl LanguageDescribeCodeTools {
    async fn describe(
        &self,
        host: super::CodeHost,
        user: &macro_user_id::user_id::MacroUserIdStr<'static>,
        cognition: Option<&std::sync::Arc<dyn cognition_core::Cognition>>,
        cancel: &tokio_util::sync::CancellationToken,
    ) -> Result<LanguageToolsDescription, CodeModeError> {
        if self.names.len() > 5 {
            return Err(CodeModeError::Invalid(
                "Request at most five SDK entities.".into(),
            ));
        }
        if self.topics.len() > LanguageTopic::ALL.len() {
            return Err(CodeModeError::Invalid(format!(
                "Request at most {} guide topics.",
                LanguageTopic::ALL.len()
            )));
        }
        let (task_documentation, tools) = entities(
            self.task.as_deref(),
            &self.names,
            !self.topics.is_empty(),
            language_entity,
            user,
            cognition,
            cancel,
        )
        .await?;
        let task_documentation = task_documentation.map(|mut task| {
            task.entities = task.entities.iter().map(language_entity).collect();
            task
        });
        Ok(LanguageToolsDescription {
            task_documentation,
            sdk_guide: match host {
                super::CodeHost::Session => OVERVIEW,
                super::CodeHost::User => USER_OVERVIEW,
            }
            .into(),
            guides: self
                .topics
                .iter()
                .map(|topic| LanguageGuide {
                    topic: *topic,
                    markdown: topic.markdown().into(),
                })
                .collect(),
            instructions: match host {
                super::CodeHost::Session => DISCOVERY,
                super::CodeHost::User => USER_DISCOVERY,
            }
            .into(),
            tools,
        })
    }
}

impl ToolAnnotated for LanguageDescribeCodeTools {
    const ANNOTATIONS: ToolAnnotations = DescribeCodeTools::ANNOTATIONS;
}

#[async_trait]
impl AsyncTool<CodeModeToolContext> for LanguageDescribeCodeTools {
    type Output = LanguageToolsDescription;

    async fn call(
        &self,
        context: ServiceContext<CodeModeToolContext>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        self.describe(
            super::CodeHost::Session,
            &request.user_id,
            context.cognition.as_ref(),
            &request.cancel,
        )
        .await
        .map_err(tool_error)
    }
}

/// The public MCP's language discovery, for a run attributed to a managed
/// session on a permissions turn.
#[async_trait]
impl AsyncTool<super::UserCodeModeToolContext> for LanguageDescribeCodeTools {
    type Output = LanguageToolsDescription;

    async fn call(
        &self,
        context: ServiceContext<super::UserCodeModeToolContext>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        self.describe(
            super::CodeHost::User,
            &request.user_id,
            context.cognition.as_ref(),
            &request.cancel,
        )
        .await
        .map_err(tool_error)
    }
}

/// Which kind's `ExecuteCode` decodes a call in a turn of `kind`, read from
/// its arguments before they are decoded, or the fix-it message for one it
/// can't run. Nothing is recorded for a refused call.
///
/// A TypeScript turn also takes an `sdk` program with no `module`: a client
/// that listed the tools while its owner had agent permissions on (macrod,
/// sandboxes, a managed public MCP session) keeps working after the flag
/// goes off, without reconnecting. It is decoded by the permissions tool and
/// the service runs it as Macro's SDK language, ungated, as it runs any
/// TypeScript turn's program (the language is TypeScript's subset, its
/// `main` gets the same `{macro, session, execution}` and returns the same
/// receipt). A `module`, which only a gated run's worker can host, is still
/// refused, and so is a TypeScript call in a permissions turn.
pub fn execute_code_kind(
    kind: CodeModeKind,
    arguments: &serde_json::Map<String, serde_json::Value>,
) -> Result<CodeModeKind, &'static str> {
    let has = |key: &str| arguments.get(key).is_some_and(|value| !value.is_null());
    match kind {
        CodeModeKind::TypeScript
            if has("module") || (has("sdk") && (has("source") || has("revise"))) =>
        {
            Err(TYPESCRIPT_ONLY_PROGRAM)
        }
        CodeModeKind::TypeScript if has("sdk") => Ok(CodeModeKind::Permissions),
        CodeModeKind::Permissions if has("source") || has("revise") => {
            Err(PERMISSIONS_ONLY_PROGRAM)
        }
        kind => Ok(kind),
    }
}

#[cfg(test)]
mod test;
