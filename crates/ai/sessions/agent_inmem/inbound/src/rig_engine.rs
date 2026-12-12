//! Composition root for the production turn engine: the shared rig agent loop
//! over the Macro product toolset.
//!
//! Consumption mirrors the scheduled-action executor
//! (`crates/ai/routines/scheduled_action/outbound/src/inprocess_executor.rs`):
//! the full static toolset, the agent-session preamble, the static Macro
//! prompt, the agent's name and handle, any session instructions, and the
//! owner's memory, with usage recorded per turn against the session owner.
//!
//! User tools (`SendEmail`, `CreateCalendarEvent`) are the chat host's
//! deferring ones, finished inside the turn: the turn's [`TurnRequest`]
//! carries a reviewer over the ACP connection, and the agent loop's
//! user-tool finisher puts each pending call to it - the session renders the
//! elicitation - then runs or rejects the tool before the model reads the
//! result. Without a reviewer (a client with no form support) a pending call
//! stays pending, as in chat.
//!
//! This is also where a session's own instructions become a system prompt.
//! Nothing has to be transported for it - the loop runs in this process - which
//! is why the in-memory runtime is the one provider that needs no wire format
//! for them. See [`system_prompt`] for how the sections are ordered.

use std::pin::Pin;
use std::sync::Arc;

use agent_loop::{
    AgentError, AgentLoop, Gemini4Client, PromptSection, ReadToolResult, StreamPart, SystemPrompt,
    ToolResultLimit, is_gemini_model, requires_gemini_4_client,
};
use agent_tools::user_tool_review::{
    ReviewError, UserToolAuthorizer, authorized_user_tool_finisher,
};
use agent_tools::{DeferredToolSet, ToolServiceContext};
use ai_toolset::{AsyncToolCollection, ToolSet as AiToolSet};
use axum::extract::FromRef;
use futures::FutureExt as _;
use macro_user_id::user_id::MacroUserIdStr;
use memory_core::MemoryService;
use model_owner::Owner;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;

use crate::ask_user::{AskUser, AskUserContext};
use agent_inmem_core::auto_model::{AutoModelSelector, DefaultAutoModel, JevAutoModel};
use agent_inmem_core::engine::{AgentIdentity, ReplyDelivery, TurnEngine, TurnRequest, TurnRole};
use agent_inmem_core::experiments::{
    AgentExperiments, ExperimentResolver, SessionScopeGuard, StaticExperiments,
};
use agent_inmem_core::session_prompt::SessionPrompts;
use agent_inmem_core::skill_routing::SessionSkills;
use agent_inmem_core::tool_gate::{NativeToolGate, NativeToolVerdict, UngatedNativeTools};
use agent_inmem_core::turn_docs::SessionDocs;
use agent_session_core::subagent_runs::{LateBoundSubagentRuns, SubagentRuns, SubagentTurnWatch};
use agent_session_inbound::toolset::SubagentToolContext;

#[path = "rig_engine/opener.rs"]
mod opener;
#[cfg(test)]
#[path = "rig_engine/test.rs"]
mod test;
#[path = "rig_engine/unseen.rs"]
mod unseen;

#[path = "rig_engine/turn_code_tools.rs"]
mod turn_code_tools;

#[cfg(test)]
#[path = "rig_engine/measure_prompt_cache.rs"]
mod measure_prompt_cache;

/// How many stream parts may sit unread before the engine pauses; keeps a
/// slow consumer from buffering a whole turn.
const PART_BUFFER: usize = 256;

const EAGER_INTERNAL_MCP_TOOLS: &[&str] = &[
    "mcp__macro_internal__PresentReview",
    "mcp__macro_internal__GetReview",
    "mcp__macro_internal__DecideReview",
    "mcp__macro_internal__ExecuteCode",
    "mcp__macro_internal__DescribeCodeTools",
    "mcp__macro_internal__ReadCodeDocs",
];

/// [`EAGER_INTERNAL_MCP_TOOLS`] with the permission tools, for a
/// [`CodeModeKind::Permissions`](agent_code_mode_core::CodeModeKind) turn.
const EAGER_PERMISSIONS_MCP_TOOLS: &[&str] = &[
    "mcp__macro_internal__PresentReview",
    "mcp__macro_internal__GetReview",
    "mcp__macro_internal__DecideReview",
    "mcp__macro_internal__ExecuteCode",
    "mcp__macro_internal__DescribeCodeTools",
    "mcp__macro_internal__ReadCodeDocs",
    "mcp__macro_internal__ShowPermissions",
    "mcp__macro_internal__ChangePermissions",
];

/// The internal tools a conversation turn of `kind` advertises eagerly.
fn eager_internal_tools(kind: agent_code_mode_core::CodeModeKind) -> &'static [&'static str] {
    match kind {
        agent_code_mode_core::CodeModeKind::TypeScript => EAGER_INTERNAL_MCP_TOOLS,
        agent_code_mode_core::CodeModeKind::Permissions => EAGER_PERMISSIONS_MCP_TOOLS,
    }
}

/// [`TurnEngine`] backed by [`agent_loop::AgentLoop`] and
/// [`agent_tools::tools_for_agent_code_mode`].
pub struct RigTurnEngine<Memory> {
    memory: Arc<Memory>,
    native_tools: Arc<NativeTools>,
    auto_model: Arc<dyn AutoModelSelector>,
    session_skills: Arc<SessionSkills>,
    session_docs: Arc<SessionDocs>,
    session_prompts: Arc<SessionPrompts>,
    tool_context: ToolServiceContext,
    gate: Arc<dyn NativeToolGate>,
    experiments: Arc<dyn ExperimentResolver>,
    scope_guard: Option<Arc<dyn SessionScopeGuard>>,
    gemini_4_client: Option<Gemini4Client>,
    supported_models: Vec<&'static str>,
    subagents: Arc<dyn SubagentRuns>,
    subagent_turn_watch: Option<Arc<SubagentTurnWatch>>,
}

impl<Memory: MemoryService> RigTurnEngine<Memory> {
    /// An engine whose tools run against `tool_context` and use the supplied
    /// memory service. Every native tool runs ungated until
    /// [`Self::with_gate`] says otherwise.
    #[must_use]
    pub fn new(memory: Memory, tool_context: ToolServiceContext) -> Self {
        Self {
            memory: Arc::new(memory),
            native_tools: Arc::new(NativeTools::new()),
            auto_model: match &tool_context.cognition_tool_context.service {
                Some(cognition) => Arc::new(JevAutoModel::new(Arc::clone(cognition))),
                None => Arc::new(DefaultAutoModel),
            },
            session_skills: Arc::new(SessionSkills::default()),
            session_docs: Arc::new(SessionDocs::default()),
            session_prompts: Arc::new(SessionPrompts::default()),
            tool_context,
            gate: Arc::new(UngatedNativeTools),
            experiments: Arc::new(StaticExperiments::default()),
            scope_guard: None,
            gemini_4_client: None,
            supported_models: agent_inmem_core::models::advertised_models(&[]),
            // Unbound until the host says how runs are opened: a delegating
            // turn's Delegate then fails instead of running anywhere else.
            subagents: Arc::new(LateBoundSubagentRuns::default()),
            subagent_turn_watch: None,
        }
    }

    /// Resolve per-turn experimental capabilities (`subagent_orchestrator`,
    /// `auto_skills`, `entity_routing`) at the turn boundary.
    #[must_use]
    pub fn with_experiments(mut self, resolver: Arc<dyn ExperimentResolver>) -> Self {
        self.experiments = resolver;
        self
    }

    /// Check whether a session carries a restricting scope before enabling
    /// `subagent_orchestrator`. Queried only when `subagent_orchestrator` is
    /// enabled (zero lookups on Flag-OFF turns).
    #[must_use]
    pub fn with_session_scope_guard(mut self, guard: Arc<dyn SessionScopeGuard>) -> Self {
        self.scope_guard = Some(guard);
        self
    }

    /// Open delegating sessions' subagent runs through `runs`.
    #[must_use]
    pub fn with_subagents(mut self, runs: Arc<dyn SubagentRuns>) -> Self {
        self.subagents = runs;
        self
    }

    /// Observe the original Delegate action before applying first-turn guidance.
    #[must_use]
    pub fn with_subagent_turn_watch(mut self, watch: Arc<SubagentTurnWatch>) -> Self {
        self.subagent_turn_watch = Some(watch);
        self
    }

    /// Ask `gate` before each of Macro's own tools runs.
    #[must_use]
    pub fn with_gate(mut self, gate: Arc<dyn NativeToolGate>) -> Self {
        self.gate = gate;
        self
    }

    /// Offer Gemini 4 in the paid Macro model catalog using its dedicated client.
    #[must_use]
    pub fn with_gemini_4_client(mut self, client: Gemini4Client) -> Self {
        self.supported_models = agent_inmem_core::models::advertised_models(client.models());
        self.gemini_4_client = Some(client);
        self
    }
}

/// Native tools never gated: asking the user something, finding or loading a
/// connected app's tools, and reading the rest of a cut result. Every
/// subagent tool (`Delegate`, `StopRun`, `MessageRun`, `SearchRuns`,
/// `ReadRun`) stays gated through [`NativeToolGate`] so `OwnerApprovalGate`
/// and `ScopedToolGate` enforce owner approval and session scopes before
/// dispatch.
const UNGATED_NATIVE_TOOLS: [&str; 4] = ["AskUser", "SearchTools", "LoadTools", "ReadToolResult"];

/// Whether a turn should run in the delegating role (exposing subagent tools
/// and `delegating.md`). Summaries, unseen background turns
/// (`ReplyDelivery::Unseen`), and child subagent runs never delegate.
fn should_delegate(
    purpose: agent_inmem_core::engine::TurnPurpose,
    delivery: ReplyDelivery,
    experiments: agent_inmem_core::experiments::AgentExperiments,
) -> bool {
    purpose != agent_inmem_core::engine::TurnPurpose::Summary
        && delivery != ReplyDelivery::Unseen
        && TurnRole::resolve(purpose, experiments) == TurnRole::Delegating
}

/// The delegating tool that waits on a subagent run.
const DELEGATE_TOOL: &str = "Delegate";

/// A turn's tools, each call to one of Macro's own asked of the gate first,
/// those that use nobody's access included. A remote MCP tool's account and
/// approvals are the egress proxy's; the gate only says whether the session
/// may call it at all.
struct GatedToolSet<Context> {
    tools: Arc<dyn AiToolSet<Context> + Send + Sync>,
    gate: Arc<dyn NativeToolGate>,
    session: agent_session_core::model::AgentSessionId,
    awaiting: Arc<agent_inmem_core::engine::AwaitingUser>,
    reviewed_tools: Vec<String>,
    /// The turn's remote MCP tools, to tell which server a call reaches.
    remote: Option<mcp_toolset::RemoteMcpToolSet>,
}

impl<Context> GatedToolSet<Context> {
    /// Whether `tool_name` is a remote MCP tool of a server other than the
    /// harness's internal one, which gates its own tools. Decided by the
    /// server the tool was registered under, never by its name's server
    /// segment, which another server's name can mangle to.
    fn reaches_remote_server(&self, tool_name: &str) -> bool {
        tool_name.starts_with(mcp_toolset::MANGLED_PREFIX)
            && self
                .remote
                .as_ref()
                .and_then(|remote| remote.server_of(tool_name))
                != Some(agent_inmem_core::mcp::MACRO_INTERNAL_MCP_NAME)
    }
}

impl<Context> AiToolSet<Context> for GatedToolSet<Context>
where
    Context: Send + Sync + 'static,
{
    fn dispatch_tool_call<'a>(
        &'a self,
        context: Context,
        request_context: ai_toolset::RequestContext,
        tool_name: &'a str,
        json: &'a serde_json::Value,
    ) -> ai_toolset::ToolCallFuture<'a> {
        Box::pin(async move {
            let mut request_context = request_context;
            // A delegation waits on its run, which can outlast the turn's
            // idle limit: the turn counts itself as waiting meanwhile.
            let _delegating = (tool_name == DELEGATE_TOOL).then(|| self.awaiting.begin());
            if self.reaches_remote_server(tool_name)
                && let Some(reason) = self.gate.refuse_remote_mcp(self.session, tool_name).await
            {
                return Ok(Err(ai_toolset::ToolCallError {
                    internal_error: anyhow::anyhow!("{tool_name} was refused before dispatch"),
                    description: reason,
                }));
            }
            let native = !UNGATED_NATIVE_TOOLS.contains(&tool_name)
                && !tool_name.starts_with(mcp_toolset::MANGLED_PREFIX);
            let arguments = if native {
                // A tool that uses nobody's access (the web, Macro's help)
                // takes no account and waits for nobody, but still asks the
                // gate: a scoped session's gate refuses it.
                let spends_owner_access =
                    agent_egress_core::approval::spends_owner_access("macro", tool_name);
                let _waiting = spends_owner_access.then(|| self.awaiting.begin());
                let verdict = if spends_owner_access
                    && self.reviewed_tools.iter().any(|name| name == tool_name)
                {
                    NativeToolVerdict::Run
                } else {
                    check_unless_cancelled(
                        self.gate.as_ref(),
                        &request_context.cancel,
                        self.session,
                        tool_name,
                        json,
                    )
                    .await
                };
                match verdict {
                    NativeToolVerdict::RunAs(user) if spends_owner_access => {
                        request_context.user_id = user;
                    }
                    // An identity-free tool takes no account to run as.
                    NativeToolVerdict::RunAs(_) | NativeToolVerdict::Run => {}
                    NativeToolVerdict::Refuse(reason) => {
                        return Ok(Err(ai_toolset::ToolCallError {
                            internal_error: anyhow::anyhow!("{tool_name} was not approved"),
                            description: reason,
                        }));
                    }
                }
                if spends_owner_access {
                    match ai_toolset::actor::ToolActor::take(json) {
                        Ok((_, arguments)) => arguments,
                        Err(error) => {
                            return Ok(Err(ai_toolset::ToolCallError {
                                description: error.to_string(),
                                internal_error: error.into(),
                            }));
                        }
                    }
                } else {
                    json.clone()
                }
            } else {
                json.clone()
            };
            if request_context.cancel.is_cancelled() {
                return Ok(Err(cancelled_call(tool_name)));
            }
            self.tools
                .dispatch_tool_call(context, request_context, tool_name, &arguments)
                .await
        })
    }

    fn request_schemas(&self) -> Option<Vec<ai_toolset::RequestSchema>> {
        self.tools.request_schemas().map(|mut tools| {
            for tool in &mut tools {
                add_native_actor_schema(&tool.name, &mut tool.schema);
            }
            tools
        })
    }

    fn searchable_catalog(&self) -> Vec<ai_toolset::SearchableTool> {
        let mut tools = self.tools.searchable_catalog();
        for tool in &mut tools {
            add_native_actor_schema(&tool.name, &mut tool.schema);
        }
        tools
    }

    fn searchable_toolset_names(&self) -> Vec<String> {
        self.tools.searchable_toolset_names()
    }

    fn routing_description<'a>(&'a self, tool_name: &'a str) -> Option<ai_toolset::ToolInfo> {
        self.tools.routing_description(tool_name)
    }
}

/// What the model hears for a call its turn's cancellation stopped.
const TURN_CANCELLED: &str = "The turn was cancelled; nothing was done.";

fn cancelled_call(tool_name: &str) -> ai_toolset::ToolCallError {
    ai_toolset::ToolCallError {
        internal_error: anyhow::anyhow!("{tool_name} was cancelled with its turn"),
        description: TURN_CANCELLED.to_owned(),
    }
}

/// Ask `gate`, giving up when the turn is cancelled. The agent loop waits for
/// running tools on cancel, so a call held for the owner must give up itself;
/// dropping the hold cancels its approval.
async fn check_unless_cancelled(
    gate: &dyn NativeToolGate,
    cancel: &CancellationToken,
    session: agent_session_core::model::AgentSessionId,
    tool: &str,
    arguments: &serde_json::Value,
) -> NativeToolVerdict {
    tokio::select! {
        biased;
        _ = cancel.cancelled() => NativeToolVerdict::Refuse(TURN_CANCELLED.to_owned()),
        verdict = gate.check(session, tool, arguments) => verdict,
    }
}

fn add_native_actor_schema(name: &str, schema: &mut schemars::Schema) {
    if !UNGATED_NATIVE_TOOLS.contains(&name)
        && !name.starts_with(mcp_toolset::MANGLED_PREFIX)
        && agent_egress_core::approval::spends_owner_access("macro", name)
        && let Some(schema) = schema.as_object_mut()
    {
        ai_toolset::actor::add_actor_schema(schema);
    }
}

#[derive(Clone)]
struct InMemToolContext {
    base: ToolServiceContext,
    ask_user: AskUserContext,
    tool_results: ToolResultLimit,
    subagents: SubagentToolContext,
}

impl FromRef<InMemToolContext> for SubagentToolContext {
    fn from_ref(context: &InMemToolContext) -> Self {
        context.subagents.clone()
    }
}

impl FromRef<InMemToolContext> for ToolServiceContext {
    fn from_ref(context: &InMemToolContext) -> Self {
        context.base.clone()
    }
}

impl FromRef<InMemToolContext> for AskUserContext {
    fn from_ref(context: &InMemToolContext) -> Self {
        context.ask_user.clone()
    }
}

impl FromRef<InMemToolContext> for ToolResultLimit {
    fn from_ref(context: &InMemToolContext) -> Self {
        context.tool_results.clone()
    }
}

fn tools_for_turn(
    base_tools: agent_tools::AiToolSet,
    supports_user_input: bool,
) -> AsyncToolCollection<InMemToolContext> {
    let tools = AsyncToolCollection::<InMemToolContext>::new()
        .add_subtoolset(base_tools)
        .add_tool::<ReadToolResult, ToolResultLimit>();
    if supports_user_input {
        tools.add_tool::<AskUser, AskUserContext>()
    } else {
        tools
    }
}

/// Native definitions contain schemas and deserializers, not a user's context.
/// Build both client-capability variants once, before the first prompt. Each
/// turn still supplies its own identity, reviewer, gate, MCP tools and memory.
struct NativeTools {
    with_user_input: Arc<AsyncToolCollection<InMemToolContext>>,
    without_user_input: Arc<AsyncToolCollection<InMemToolContext>>,
    /// An unseen turn's native tools: only the pager for its cut results;
    /// code mode comes from the MCP servers.
    unseen: Arc<AsyncToolCollection<InMemToolContext>>,
    /// A delegating turn's tools: delegate, stop/message, and find or read
    /// earlier runs. The same for every turn, so its prompt prefix never changes.
    delegating: Arc<AsyncToolCollection<InMemToolContext>>,
    prompt: String,
    /// [`Self::prompt`] without area guidance, for turns that route SDK
    /// entities.
    routed_prompt: String,
    /// [`Self::prompt`] and [`Self::routed_prompt`] for a turn with agent
    /// permissions on, which say how its `ExecuteCode` differs.
    permissions_prompt: String,
    permissions_routed_prompt: String,
    deferred: Arc<[ai_toolset::SearchableTool]>,
    /// Every native tool's name, for the opening line's model to guess the
    /// direction a reply will take.
    tool_names: String,
}

impl NativeTools {
    /// The code-mode toolset: the SDK in place of every direct tool it covers.
    fn new() -> Self {
        let tools = agent_tools::tools_for_agent_code_mode();
        let base_tools = Arc::into_inner(tools.toolset)
            .expect("tools_for_agent_code_mode should return a fresh, uniquely owned collection");
        let other_tools = Arc::into_inner(agent_tools::tools_for_agent_code_mode().toolset)
            .expect("tools_for_agent_code_mode should return a fresh, uniquely owned collection");
        let with_user_input = tools_for_turn(base_tools, true);
        let tool_names = with_user_input
            .tools
            .keys()
            .map(String::as_str)
            .chain(tools.deferred.iter().map(|tool| tool.name.as_str()))
            .collect::<Vec<_>>()
            .join(", ");
        Self {
            with_user_input: Arc::new(with_user_input),
            without_user_input: Arc::new(tools_for_turn(other_tools, false)),
            unseen: Arc::new(
                AsyncToolCollection::<InMemToolContext>::new()
                    .add_tool::<ReadToolResult, ToolResultLimit>(),
            ),
            delegating: Arc::new(
                AsyncToolCollection::<InMemToolContext>::new()
                    .add_subtoolset(agent_session_inbound::toolset::subagent_toolset()),
            ),
            prompt: tools.prompt.to_string(),
            routed_prompt: tools.routed_prompt.to_string(),
            // The SDK guidance the shared prompt inlines, rewritten where it
            // contradicts the SDK language, then the language's own prompt.
            permissions_prompt: format!(
                "{}{}",
                agent_code_mode_inbound::toolset::permissions::in_language(
                    &tools.prompt.to_string()
                ),
                agent_code_mode_inbound::toolset::permissions::PERMISSIONS_PROMPT
            ),
            permissions_routed_prompt: format!(
                "{}{}",
                agent_code_mode_inbound::toolset::permissions::in_language(
                    &tools.routed_prompt.to_string()
                ),
                agent_code_mode_inbound::toolset::permissions::PERMISSIONS_PROMPT
            ),
            deferred: tools.deferred,
            tool_names,
        }
    }

    /// The static Macro prompt of a turn of `kind`, routed or not.
    fn tools_prompt(&self, kind: agent_code_mode_core::CodeModeKind, routed: bool) -> &str {
        use agent_code_mode_core::CodeModeKind;
        match (kind, routed) {
            (CodeModeKind::TypeScript, false) => &self.prompt,
            (CodeModeKind::TypeScript, true) => &self.routed_prompt,
            (CodeModeKind::Permissions, false) => &self.permissions_prompt,
            (CodeModeKind::Permissions, true) => &self.permissions_routed_prompt,
        }
    }

    fn for_turn(&self, supports_user_input: bool) -> Arc<AsyncToolCollection<InMemToolContext>> {
        Arc::clone(if supports_user_input {
            &self.with_user_input
        } else {
            &self.without_user_input
        })
    }
}

impl<Memory: MemoryService> TurnEngine for RigTurnEngine<Memory> {
    fn supported_models(&self) -> &[&str] {
        &self.supported_models
    }

    fn run_turn(&self, request: TurnRequest) -> mpsc::Receiver<Result<StreamPart, AgentError>> {
        let (parts, receiver) = mpsc::channel(PART_BUFFER);
        let memory = Arc::clone(&self.memory);
        let native_tools = Arc::clone(&self.native_tools);
        let auto_model = Arc::clone(&self.auto_model);
        let session_skills = Arc::clone(&self.session_skills);
        let session_docs = Arc::clone(&self.session_docs);
        let session_prompts = Arc::clone(&self.session_prompts);
        let tool_context = self.tool_context.clone();
        let gate = Arc::clone(&self.gate);
        let experiments_resolver = Arc::clone(&self.experiments);
        let scope_guard = self.scope_guard.clone();
        let gemini_4_client = self.gemini_4_client.clone();
        let subagents = Arc::clone(&self.subagents);
        let subagent_turn_watch = self.subagent_turn_watch.clone();
        let metering = agent_loop::MeteringContext::current();
        // A turn whose content is withheld keeps it withheld in its task.
        let withheld = genai_telemetry::content_withheld();
        tokio::spawn(genai_telemetry::withhold_content_if(
            withheld,
            agent_loop::MeteringContext::carry(metering, async move {
                let mut request = request;
                let Some(model) = select_auto_model(auto_model.as_ref(), &request).await else {
                    return;
                };
                request.model = model;
                // Every Gemini model replays through one path; any other
                // model reads the plain history.
                if is_gemini_model(&request.model) {
                    let mut gemini = request
                        .gemini
                        .take()
                        .unwrap_or_else(agent_inmem_core::gemini_replay::GeminiTurn::empty);
                    gemini.start(request.session_id, &request.model);
                    if request.purpose.is_conversation() {
                        // User messages keep the images the attachment
                        // layer already inlined.
                        let resolved = std::mem::take(&mut request.messages);
                        request.messages = gemini.take_messages(resolved);
                    }
                    request.gemini = Some(gemini);
                    // Gemini replays through its own state, and its messages
                    // no longer line up with recorded rounds.
                    request.rounds = Vec::new();
                } else {
                    request.gemini = None;
                }
                let experiments = resolve_turn_experiments(
                    experiments_resolver.as_ref(),
                    scope_guard.as_deref(),
                    &request,
                )
                .await;
                let is_user_conversation =
                    request.purpose.is_conversation() && matches!(request.owner, Owner::User(_));
                let routes = is_user_conversation && experiments.auto_skills;
                let entities_routed = is_user_conversation && experiments.entity_routing;
                let initial_delegate_action = experiments.first_delegate_sdk_guidance
                    && subagent_turn_watch
                        .as_ref()
                        .zip(request.action_id)
                        .is_some_and(|(watch, action)| {
                            watch.is_initial_delegate_action(request.session_id, action)
                        });
                if let Err(error) = code_tools_listed(&request, experiments) {
                    let _ = parts.send(Err(error)).await;
                    return;
                }
                // The product toolset makes this future large. Keep its state
                // on the heap when adding the panic boundary, including in
                // unoptimized local builds with Tokio's default worker stack.
                let routing = TurnRouting {
                    routes,
                    sessions: &session_skills,
                    docs: &session_docs,
                    prompts: &session_prompts,
                    entities: entities_routed,
                    initial_delegate_action,
                    gemini_4_client: gemini_4_client.as_ref(),
                    subagents,
                };
                let turn = Box::pin(drive_turn(
                    memory.as_ref(),
                    &native_tools,
                    routing,
                    tool_context,
                    gate,
                    experiments,
                    request,
                    &parts,
                ));
                forward_turn_result(turn, &parts).await;
            })
            .in_current_span(),
        ));
        receiver
    }

    fn release_session(&self, session_id: agent_session_core::model::AgentSessionId) {
        self.session_prompts.release(session_id);
    }
}

// Closing the stream alone means success to the ACP consumer. A panic in
// provider initialization must therefore become an explicit failed turn.
async fn forward_turn_result(
    turn: impl Future<Output = Result<(), AgentError>>,
    parts: &mpsc::Sender<Result<StreamPart, AgentError>>,
) {
    let result = std::panic::AssertUnwindSafe(turn)
        .catch_unwind()
        .await
        .unwrap_or_else(|_| {
            Err(AgentError::Other(anyhow::anyhow!(
                "The agent runtime ended unexpectedly. Please retry this message."
            )))
        });
    if let Err(error) = result {
        let _ = parts.send(Err(error)).await;
    }
}

// Auto is a picker entry, not a routable id: the turn's prompt decides the
// model it runs on. Every other id passes through.
async fn select_auto_model(
    selector: &dyn AutoModelSelector,
    request: &TurnRequest,
) -> Option<String> {
    if request.model != agent_inmem_core::models::AUTO_MODEL {
        return Some(request.model.clone());
    }
    let Owner::User(owner) = &request.owner else {
        return Some(agent_inmem_core::models::resolve(&request.model).to_owned());
    };
    let prompt = request
        .messages
        .iter()
        .rev()
        .find(|message| message.role == agent_loop::types::Role::User)
        .and_then(|message| message.content.user_message_text())
        .unwrap_or_default();
    tokio::select! {
        biased;
        _ = request.cancel.cancelled() => None,
        model = selector.select(owner, &prompt) => Some(model.to_owned()),
    }
}

/// What a turn loads on its own: the user's skills (and what its session has
/// loaded already), and the SDK areas its request needs.
struct TurnRouting<'a> {
    gemini_4_client: Option<&'a Gemini4Client>,
    routes: bool,
    sessions: &'a SessionSkills,
    docs: &'a SessionDocs,
    prompts: &'a SessionPrompts,
    entities: bool,
    initial_delegate_action: bool,
    /// Where a delegating turn's runs are opened.
    subagents: Arc<dyn SubagentRuns>,
}

/// Route the turn's request to the user's skills. Boxed: the skill service's
/// listing future is deep enough to overflow the turn's own future type.
fn select_skills<'a>(
    context: &'a ToolServiceContext,
    owner: &'a MacroUserIdStr<'static>,
    request: cognition_core::RoutingRequest<'a>,
    already_loaded: &'a [uuid::Uuid],
    cancel: &'a CancellationToken,
) -> Pin<Box<dyn Future<Output = skills_core::selection::SkillSelection> + Send + 'a>> {
    Box::pin(skills_core::selection::select_skills(
        context.skill_tool_context.service.as_ref(),
        context.cognition_tool_context.service.as_ref(),
        owner,
        request,
        already_loaded,
        cancel,
    ))
}

/// Resolve per-turn experimental capabilities through `resolver`, then enforce
/// structural delegation guards:
/// - non-user owners and summaries return fail-closed defaults with zero calls;
/// - child subagent runs (`TurnPurpose::Subagent`) and unseen turns
///   (`ReplyDelivery::Unseen`) always clear `subagent_orchestrator`;
/// - scoped sessions clear `subagent_orchestrator`, consulting `scope_guard`
///   only when `subagent_orchestrator` is enabled (zero DB queries on Flag-OFF).
async fn resolve_turn_experiments(
    resolver: &dyn ExperimentResolver,
    scope_guard: Option<&dyn SessionScopeGuard>,
    request: &TurnRequest,
) -> AgentExperiments {
    let Owner::User(owner) = &request.owner else {
        return AgentExperiments::default();
    };
    if !request.purpose.is_conversation() {
        return AgentExperiments::default();
    }
    let mut experiments = resolver.resolve(owner).await;
    if request.purpose == agent_inmem_core::engine::TurnPurpose::Subagent
        || request.delivery == ReplyDelivery::Unseen
    {
        experiments = experiments.without_delegation();
    }
    if experiments.subagent_orchestrator
        && let Some(guard) = scope_guard
        && guard.is_scoped(request.session_id).await
    {
        experiments = experiments.without_delegation();
    }
    experiments
}

// A user's conversation turn needs the code-mode tools: every one runs code
// mode, and there is no direct-tools fallback. Summaries advertise no tools,
// and turns of other owners are refused when they run.
fn code_tools_listed(
    request: &TurnRequest,
    experiments: AgentExperiments,
) -> Result<(), AgentError> {
    let Owner::User(_) = &request.owner else {
        return Ok(());
    };
    if !request.purpose.is_conversation() {
        return Ok(());
    }
    // A delegating turn calls no code tools; its runs do.
    if should_delegate(request.purpose, request.delivery, experiments) {
        return Ok(());
    }
    if agent_inmem_core::mcp::has_code_mode_tools(request.mcp_tools.as_ref()) {
        Ok(())
    } else {
        tracing::error!("code-mode tools unavailable; refusing the turn");
        Err(AgentError::Other(anyhow::anyhow!(
            "The code runner is unavailable, so this turn could not run."
        )))
    }
}

#[allow(clippy::too_many_arguments)]
async fn drive_turn(
    memory: &impl MemoryService,
    native_tools: &NativeTools,
    routing: TurnRouting<'_>,
    base_context: ToolServiceContext,
    gate: Arc<dyn NativeToolGate>,
    experiments: AgentExperiments,
    request: TurnRequest,
    parts: &mpsc::Sender<Result<StreamPart, AgentError>>,
) -> Result<(), AgentError> {
    let TurnRequest {
        gemini,
        rounds,
        history_generation,
        action_id: _,
        purpose,
        delivery,
        session_id,
        awaiting,
        owner,
        feature,
        model,
        reasoning_effort,
        speed,
        identity,
        instructions,
        messages,
        mcp_tools,
        cancel,
        user_input,
        reviewer,
        funding,
        code_mode_kind,
    } = request;
    let started = tokio::time::Instant::now();

    // A turn runs as a person: tools act with the owner's identity, the
    // memory is theirs, and usage is billed to them. A session owned by
    // anything else has no turn to run here, and says so instead of running
    // as somebody it is not.
    let owner = match owner {
        Owner::User(owner) => owner,
        other => {
            return Err(AgentError::Other(anyhow::anyhow!(
                "in-process turns run as the session owner, who must be a user; \
                 this session is owned by a {}",
                other.owner_type()
            )));
        }
    };

    // A summary turn condenses the conversation for its continuation: it
    // reads no memory, offers the model no tools, and is read, not shown, so
    // no opening line races it.
    let summarizing = purpose == agent_inmem_core::engine::TurnPurpose::Summary;
    // A turn nobody watches gets code mode and what its opener gave it, not a
    // conversation's prompt and tools (see `unseen`). Unseen turns never
    // delegate so background/scoped workflows keep their `CodeModeOnly` path.
    let unseen = delivery == ReplyDelivery::Unseen;
    // One composition dispatch from `(purpose, experiments)`: a delegating
    // turn only exposes subagent tools; a child subagent run has nobody to
    // ask so it gets no question or review tools; Flag-OFF is untouched.
    let role = TurnRole::resolve(purpose, experiments);
    let delegating = should_delegate(purpose, delivery, experiments);
    let (user_input, reviewer) = if role == TurnRole::Subagent {
        (None, None)
    } else {
        (user_input, reviewer)
    };
    // An unseen session keeps TypeScript code mode whatever the flag.
    let code_mode_kind = if unseen {
        agent_code_mode_core::CodeModeKind::TypeScript
    } else {
        code_mode_kind
    };
    let reasoning_effort = unseen_effort(unseen, &model, reasoning_effort);
    if !funding.serves(&model) {
        return Err(AgentError::Other(anyhow::anyhow!(
            "the agent's API key does not serve {model}"
        )));
    }
    // The opening line runs on Macro's own fast model, so a turn the agent's
    // key pays for goes without one; so does a reply read only once it is
    // finished, which gains nothing from it, and a custom agent's session
    // with instructions, which the fast model never reads (`opens_replies`).
    let frontier = requires_gemini_4_client(&model);
    // An opener's text is not part of Gemini's signed native response.
    let opening = !summarizing
        && !frontier
        && funding.agent_key().is_none()
        && opens_replies(delivery, identity.as_ref(), instructions.as_deref());

    // Started before anything else so its line is out before the turn's
    // model has a first token.
    let usage_ctx = ai_usage_core::UsageContext::new(feature, owner.clone())
        .with_agent_session(Some(session_id.as_uuid()));
    let agent = identity.as_ref().map_or_else(
        || "Macro".to_owned(),
        |identity| format!("{} (@{})", identity.name, identity.handle),
    );
    // How the race went, on one span per turn. `outcome` is `complete` (turn 1
    // line was the whole reply), `opening` (the line opened the turn's reply),
    // `silent` (no line fit this follow-up), `refused_complete` (a follow-up
    // emitted `|true` and was dropped), `turn_first` (the turn's model spoke
    // first), `no_verdict` (the fast model failed or answered without one) or
    // `timeout`.
    let opener_span = if !opening {
        tracing::Span::none()
    } else {
        tracing::info_span!(
            "agent.opener",
            agent.opener.model = opener::MODEL,
            agent.opener.outcome = tracing::field::Empty,
            agent.opener.verdict_ms = tracing::field::Empty,
            agent.opener.line_chars = tracing::field::Empty,
            agent.opener.turn_first_part_ms = tracing::field::Empty,
        )
    };
    let follow_up = opener::is_follow_up(&messages);
    // A closed receiver has no verdict, and the turn's own stream follows.
    let opening_line = if !opening {
        mpsc::channel(1).1
    } else {
        opener_span.in_scope(|| {
            opener::spawn(
                base_context.recorder.clone(),
                usage_ctx.clone(),
                &opener::Speaker {
                    agent: &agent,
                    model: agent_inmem_core::models::display_name(&model),
                },
                &native_tools.tool_names,
                &messages,
                follow_up,
            )
        })
    };
    // Chat's tools with the session's prompt: the user tools (`SendEmail`,
    // `CreateCalendarEvent`) defer to the user, and this runtime finishes
    // them in the turn through `reviewer`.
    // A conversation's memory joins its prompt once the session has frozen
    // what its prompt says (see `session_prompt`); a summary reads none.
    let (mut system_prompt, toolset, deferred, received_docs, loaded_skills, conversation) =
        if summarizing {
            (
                SystemPrompt::from(instructions.unwrap_or_default()),
                Arc::new(AsyncToolCollection::<InMemToolContext>::new()),
                Arc::from(Vec::new()),
                Vec::new(),
                Vec::new(),
                None,
            )
        } else if delegating {
            // The same prompt and tools for every turn of the session: no SDK
            // documentation, skills or apps ride on its requests, and memory
            // freezes at turn 1 via `session_prompts`, so its whole prefix is
            // read back from the cache turn after turn.
            let user_messages: Vec<String> = messages
                .iter()
                .filter(|message| message.role == agent_loop::types::Role::User)
                .filter_map(|message| message.content.user_message_text())
                .collect();
            let user_memory = fetch_user_memory(memory, &owner).await;
            (
                delegating_system_prompt(
                    session_id,
                    delivery,
                    identity.as_ref(),
                    instructions.as_deref(),
                    // Joins once the session has frozen it, below.
                    None,
                ),
                Arc::clone(&native_tools.delegating),
                Arc::from(Vec::new()),
                Vec::new(),
                Vec::new(),
                Some((user_messages, user_memory)),
            )
        } else {
            let user_messages: Vec<String> = messages
                .iter()
                .filter(|message| message.role == agent_loop::types::Role::User)
                .filter_map(|message| message.content.user_message_text())
                .collect();
            let requested = user_messages.last().cloned().unwrap_or_default();
            // Docs and skills route on the same request, so a follow-up keeps what
            // the conversation is using.
            let request = cognition_core::RoutingRequest {
                latest: &requested,
                previous: user_messages.iter().rev().nth(1).map(String::as_str),
            };
            // Routed turns leave area guidance out of the prompt; the entities the
            // request needs bring theirs, with their indexes, on the request.
            // An unseen turn is routed the same way, unless its opener gave the
            // documentation (see `routes_documentation`).
            let picks = routes_documentation(delivery, instructions.as_deref());
            let guide_first = picks
                && !routing.entities
                && is_first_delegate_turn(
                    routing.initial_delegate_action,
                    role,
                    delivery,
                    &messages,
                );
            let docs = async {
                if !picks {
                    return (agent_code_mode_core::SelectedDocumentation::default(), None);
                }
                let cognition = base_context.cognition_tool_context.service.as_ref();
                if guide_first {
                    return agent_code_mode_core::select_initial_delegate_documentation(
                        &owner, request, cognition, &cancel,
                    )
                    .await;
                }
                let docs = agent_code_mode_core::select_documentation(
                    &owner,
                    request,
                    cognition,
                    if routing.entities || unseen {
                        agent_code_mode_core::Guidance::Selected
                    } else {
                        agent_code_mode_core::Guidance::Inline
                    },
                    &cancel,
                )
                .await;
                (docs, None)
            };
            let loaded_skills = async {
                if !routing.routes || unseen {
                    return Vec::new();
                }
                let selection = select_skills(
                    &base_context,
                    &owner,
                    request,
                    &routing.sessions.loaded_ids(session_id),
                    &cancel,
                )
                .await;
                routing.sessions.add(
                    session_id,
                    user_messages.len().saturating_sub(1),
                    selection.loaded,
                )
            };
            let (user_memory, (mut sdk_docs, mut turn_override), loaded_skills) =
                tokio::join!(fetch_user_memory(memory, &owner), docs, loaded_skills);
            // A permissions turn reads the routed guidance in the SDK language.
            if code_mode_kind == agent_code_mode_core::CodeModeKind::Permissions {
                sdk_docs = permissions_docs(sdk_docs);
                turn_override = turn_override.map(permissions_docs);
            }
            let selected = turn_override.is_some();
            let tools_prompt =
                native_tools.tools_prompt(code_mode_kind, routing.entities || selected);
            let mut prompt = system_prompt(
                &tools_prompt,
                session_id,
                delivery,
                role,
                identity.as_ref(),
                instructions.as_deref(),
                // Joins once the session has frozen it, below.
                None,
            );
            let latest_request = user_messages.len().checked_sub(1);
            let received_docs = routing.docs.add_with_turn_override(
                session_id,
                &user_messages,
                sdk_docs,
                turn_override,
            );
            // What this request carries: the parts of its selection no earlier
            // request holds.
            let sent = received_docs
                .iter()
                .find(|(request, _)| Some(*request) == latest_request)
                .map_or("", |(_, docs)| docs.as_str());
            prompt.record(PromptSection::SdkDocs, sent);
            if guide_first {
                let span = tracing::Span::current();
                span.record(
                    "agent.turn.first_delegate_sdk_guidance.result",
                    if selected { "selected" } else { "fallback" },
                );
                span.record(
                    "agent.turn.first_delegate_sdk_guidance.bytes",
                    tools_prompt.len() + sent.len(),
                );
            }
            let conversation = Some((user_messages, user_memory));
            if unseen {
                (
                    prompt,
                    Arc::clone(&native_tools.unseen),
                    Arc::from(Vec::new()),
                    received_docs,
                    loaded_skills,
                    conversation,
                )
            } else {
                (
                    prompt,
                    native_tools.for_turn(user_input.is_some()),
                    Arc::clone(&native_tools.deferred),
                    received_docs,
                    loaded_skills,
                    conversation,
                )
            }
        };
    // Carry the feature on the context so AI calls made by tools are attributed to it,
    // and record whatever the tools spend as part of this session.
    let mut tool_context = base_context.clone();
    tool_context.usage_context = usage_ctx.clone();
    tool_context.recorder =
        ai_usage_core::for_agent_session(base_context.recorder.clone(), session_id.as_uuid());
    // The tools act as the session's bot, delegated for the owner: its writes
    // are attributed to it and presented under its name, not Macro's.
    if let Some(identity) = &identity {
        tool_context = tool_context
            .with_actor(identity.bot)
            .with_actor_name(&identity.name);
    }
    // Results too long for the model to read whole are cut, the turn's as
    // they arrive and earlier ones as history is replayed below, and kept
    // here for `ReadToolResult`.
    let tool_results = ToolResultLimit::default();
    let tool_context = InMemToolContext {
        base: tool_context,
        ask_user: AskUserContext {
            requester: user_input,
        },
        tool_results: tool_results.clone(),
        subagents: SubagentToolContext {
            runs: Arc::clone(&routing.subagents),
            session: session_id,
        },
    };

    // GenAI telemetry stays off here: this runtime's turns and tool calls
    // reach the session actor as ACP frames, and the actor projects those onto
    // `invoke_agent` / `execute_tool` spans for every harness alike. Enriching
    // rig's spans too would report each turn twice.
    // Calls stream as the model writes them, so the transcript shows a call
    // from the moment it is named rather than once its arguments are whole.
    let mut agent_loop = AgentLoop::new(base_context.recorder.clone())
        .with_model(&model)
        .with_reasoning_effort(reasoning_effort)
        .with_speed(speed)?
        .with_genai_telemetry(false)
        .with_streamed_tool_calls()
        .with_tool_result_limit(tool_results.clone());
    let gemini_replay = gemini.map(|gemini| gemini.replay);
    if let Some(replay) = &gemini_replay {
        agent_loop = agent_loop.with_gemini_replay(replay.clone(), routing.gemini_4_client)?;
    }
    // Only the loop's own model calls run on the agent's key, so only they are
    // recorded against it; tools keep `usage_ctx`, since they call models on
    // Macro's keys.
    let loop_usage = match funding.agent_key() {
        Some(key) => {
            agent_loop = agent_loop.with_provider_api_key(key.key.expose())?;
            usage_ctx.with_agent_api_key(key.bot_id)
        }
        None => usage_ctx,
    };
    let mut reviewed_tools = Vec::new();
    if let Some(reviewer) = reviewer.filter(|_| !summarizing) {
        reviewed_tools = toolset.user_tools.keys().cloned().collect();
        let tools = Arc::clone(&toolset);
        let context = tool_context.clone();
        let gate = Arc::clone(&gate);
        let cancel = cancel.clone();
        let awaiting = Arc::clone(&awaiting);
        agent_loop = agent_loop.with_user_tool_finisher(Arc::new(
            move |mut call: agent_loop::PendingUserTool| {
                let tools = Arc::clone(&tools);
                let context = context.clone();
                let gate = Arc::clone(&gate);
                let cancel = cancel.clone();
                let reviewer = Arc::clone(&reviewer);
                let awaiting = Arc::clone(&awaiting);
                Box::pin(async move {
                    if !tools.user_tools.contains_key(&call.tool_name) {
                        return None;
                    }
                    let (actor, arguments) = match ai_toolset::actor::ToolActor::take(&call.args) {
                        Ok(selection) => selection,
                        Err(error) => {
                            return Some(agent_loop::FinishedUserTool::Error(error.to_string()));
                        }
                    };
                    let authorize_cancel = cancel.clone();
                    let authorize: UserToolAuthorizer = Arc::new(move |name, mut args| {
                        let gate = Arc::clone(&gate);
                        let cancel = authorize_cancel.clone();
                        let awaiting = Arc::clone(&awaiting);
                        Box::pin(async move {
                            args[ai_toolset::actor::ACTING_AS] = serde_json::to_value(actor)
                                .map_err(|error| ReviewError::Failed(error.to_string()))?;
                            let _waiting = awaiting.begin();
                            let verdict = check_unless_cancelled(
                                gate.as_ref(),
                                &cancel,
                                session_id,
                                &name,
                                &args,
                            )
                            .await;
                            match verdict {
                                NativeToolVerdict::RunAs(user) => Ok(user),
                                NativeToolVerdict::Refuse(reason) => {
                                    Err(ReviewError::Failed(reason))
                                }
                                NativeToolVerdict::Run => Err(ReviewError::Failed(
                                    "Could not resolve the tool actor.".into(),
                                )),
                            }
                        })
                    });
                    call.args = arguments;
                    authorized_user_tool_finisher(tools, context, reviewer, cancel, authorize)(call)
                        .await
                })
            },
        ));
    }
    // Native tools use the actor gate unless the installed finisher authorizes
    // their final reviewed arguments. Remote MCP tools are first put to the
    // gate's `refuse_remote_mcp`, then to the egress proxy's.
    // Keep remote MCP tools alongside the native and AskUser tools. The
    // finisher above reviews only Macro's native user tools.
    let mcp_tools = mcp_tools.filter(|_| !summarizing && !delegating);
    let remote = mcp_tools.clone();
    let toolset: Arc<dyn AiToolSet<_> + Send + Sync> = match mcp_tools {
        Some(mcp) if unseen => Arc::new(
            mcp_toolset::CombinedToolSet::new(toolset, unseen::CodeModeOnly::new(mcp))
                .with_eager_mcp_tools(agent_inmem_core::mcp::CODE_MODE_MCP_TOOLS),
        ),
        Some(mcp) => Arc::new(
            mcp_toolset::CombinedToolSet::new(
                toolset,
                turn_code_tools::TurnCodeTools::new(mcp, code_mode_kind),
            )
            .with_eager_mcp_tools(eager_internal_tools(code_mode_kind)),
        ),
        None => toolset,
    };
    // Most of Macro's tools go out by name only; the model loads the rest.
    let toolset: Arc<dyn AiToolSet<_> + Send + Sync> =
        Arc::new(DeferredToolSet::new(toolset, deferred));
    let toolset: Arc<dyn AiToolSet<_> + Send + Sync> = Arc::new(GatedToolSet {
        tools: toolset,
        gate,
        session: session_id,
        awaiting,
        reviewed_tools,
        remote,
    });
    // The memory and integrations the session's prompt began with stay in
    // it; a change since rides on the request that first saw it.
    let prompt_updates = match conversation {
        Some((user_messages, user_memory)) => {
            let frozen = routing.prompts.freeze(
                session_id,
                history_generation,
                &user_messages,
                agent_inmem_core::session_prompt::PromptFacts {
                    memory: user_memory,
                    integrations: toolset.searchable_toolset_names(),
                },
            );
            push_memory(&mut system_prompt, frozen.facts.memory.as_deref());
            agent_loop = agent_loop.with_connected_integrations(frozen.facts.integrations);
            frozen.updates
        }
        None => Vec::new(),
    };
    let session = agent_loop
        .session(toolset, Arc::new(tool_context), system_prompt, loop_usage)
        .await;
    let (mut session, loop_cancel) = session.cancellable();

    // Bridge the caller's token onto the loop's own; aborted with the turn so
    // an uncancelled token does not strand the forwarder.
    let forward = tokio_util::task::AbortOnDropHandle::new(tokio::spawn({
        let loop_cancel = loop_cancel.clone();
        let cancel = cancel.clone();
        async move {
            cancel.cancelled().await;
            loop_cancel.cancel();
        }
    }));

    // Documentation and loaded skills ride with the request that received
    // them, in the model's copy of the conversation only.
    let mut messages = messages;
    agent_inmem_core::turn_docs::inject(&mut messages, &received_docs);
    agent_inmem_core::skill_routing::inject(&mut messages, &loaded_skills);
    agent_inmem_core::turn_docs::inject(&mut messages, &prompt_updates);
    // Earlier turns read as their requests did, reasoning included, when
    // the model that wrote them serves this one too.
    let rig_messages =
        agent_loop::to_rig_messages_replaying(&messages, &tool_results, &model, &rounds);
    let result = async {
        let stream = session.send_message(rig_messages).await?;
        opener::forward_turn(
            stream,
            opening_line,
            follow_up,
            started,
            &opener_span,
            gemini_replay.as_ref(),
            &loop_cancel,
            parts,
        )
        .await
    }
    .await;
    forward.abort();
    result
}

/// The turn's system prompt, ordered so the longest possible prefix is
/// cached: the agent-session preamble (which notes that an opening line may
/// already be out, see [`opener`]; a session whose replies never get one, see
/// [`opens_replies`], is told otherwise in its own part) and the static Macro
/// prompt (how to use the product: mentions, tools, terminology), which are
/// the same for every session of every agent; then the agent's identity, the
/// session's own instructions when there are any, which session this is, and
/// the owner's memory when there is any. The SDK documentation picked for a
/// turn is not here: it rides on the turn's request
/// ([`agent_inmem_core::turn_docs`]).
///
/// The prompt is split after the static Macro prompt, so every session reads
/// it back from the cache whatever its agent or instructions. Identity opens
/// the session's part so a named agent (even one with no instructions) knows
/// who it is before its instructions, and `<session_instructions>` follows
/// the standing prompt so the model reads it as the caller's word — the same
/// reason DCS puts `additional_instructions` after the standing prompt.
/// Memory stays after the instructions so a remembered fact is never read as
/// an instruction.
///
/// A subagent run keeps its agent's instructions and adds its role after
/// them: one delegated task, reported back (`agent_prompts::subagent`).
///
/// An unseen turn splits after its identity and instructions instead: its
/// opener gives every session of its kind the same ones (every routine
/// draft's), so they are read back from the cache across those sessions.
fn system_prompt(
    tools_prompt: &impl std::fmt::Display,
    session_id: agent_session_core::model::AgentSessionId,
    delivery: ReplyDelivery,
    role: TurnRole,
    identity: Option<&AgentIdentity>,
    instructions: Option<&str>,
    user_memory: Option<&str>,
) -> SystemPrompt {
    let mut prompt = SystemPrompt::default();
    let opened = opens_replies(delivery, identity, instructions);
    let identity = identity.map(|identity| {
        format!(
            "\n{}",
            agent_prompts::agent_identity::render(&identity.name, &identity.handle)
        )
    });
    // Blank instructions are "none" stated clumsily. A delimited section with
    // nothing in it is worse than no section: the model has to decide what an
    // empty instruction means.
    let instructions = stated(instructions)
        .map(|text| format!("\n<session_instructions>\n{text}\n</session_instructions>"));
    let subagent_role = (role == TurnRole::Subagent)
        .then(|| format!("\n{}", agent_prompts::subagent::PROMPT.trim_end()));
    // A turn nobody watches has neither a conversation to write for nor the
    // tools `tools_prompt` describes. Its opener sends every session of its
    // kind (every routine draft) the same instructions, so they join the
    // cached shared block and are read back across sessions.
    if delivery == ReplyDelivery::Unseen {
        prompt.push_shared(PromptSection::Preamble, unseen::PROMPT);
        if let Some(identity) = &identity {
            prompt.push_shared(PromptSection::Identity, identity);
        }
        if let Some(instructions) = &instructions {
            prompt.push_shared(PromptSection::SessionInstructions, instructions);
        }
        if let Some(subagent_role) = &subagent_role {
            prompt.push_shared(PromptSection::SubagentRole, subagent_role);
        }
    } else {
        prompt.push_shared(
            PromptSection::Preamble,
            &agent_prompts::agent_session::PROMPT.to_string(),
        );
        prompt.push_shared(PromptSection::MacroPrompt, &tools_prompt.to_string());
        if let Some(identity) = &identity {
            prompt.push(PromptSection::Identity, identity);
        }
        if let Some(instructions) = &instructions {
            prompt.push(PromptSection::SessionInstructions, instructions);
        }
        if let Some(subagent_role) = &subagent_role {
            prompt.push(PromptSection::SubagentRole, subagent_role);
        }
        // An unseen turn has no ContentSearch to look back with.
        prompt.push(
            PromptSection::SessionNote,
            &format!(
                "\n<agent_session>\nThis conversation is agent session {session_id}. Once it grows \
                 long, its earlier part is summarized to keep it within your context. To find the exact \
                 words of anything said earlier, summarized or not, run ContentSearch with \
                 agentSessionIds [\"{session_id}\"]. ContentSearch remains a direct tool for scoped session-history search.\n</agent_session>"
            ),
        );
    }
    // The shared preamble says an opening line may be out; a conversation
    // whose replies never get one is told otherwise. An unseen turn's
    // prompt says nothing of openers.
    if delivery != ReplyDelivery::Unseen && !opened {
        prompt.push(
            PromptSection::OpenerNote,
            &format!("\n{}", opener::NOT_OPENED),
        );
    }
    push_memory(&mut prompt, user_memory);
    prompt
}

/// A delegating turn's system prompt, ordered like [`system_prompt`]: the
/// delegating preamble shared by every delegating session, then the session's
/// identity, instructions, note and the owner's memory.
fn delegating_system_prompt(
    session_id: agent_session_core::model::AgentSessionId,
    delivery: ReplyDelivery,
    identity: Option<&AgentIdentity>,
    instructions: Option<&str>,
    user_memory: Option<&str>,
) -> SystemPrompt {
    let mut prompt = SystemPrompt::default();
    prompt.push_shared(
        PromptSection::Preamble,
        &agent_prompts::DELEGATING_SESSION_PROMPT.to_string(),
    );
    if let Some(identity) = identity {
        prompt.push(
            PromptSection::Identity,
            &format!(
                "\n{}",
                agent_prompts::agent_identity::render(&identity.name, &identity.handle)
            ),
        );
    }
    if let Some(text) = stated(instructions) {
        prompt.push(
            PromptSection::SessionInstructions,
            &format!("\n<session_instructions>\n{text}\n</session_instructions>"),
        );
    }
    prompt.push(
        PromptSection::SessionNote,
        &format!(
            "\n<agent_session>\nThis conversation is agent session {session_id}. Once it grows \
             long, its earlier part is summarized; SearchRuns and ReadRun still find every \
             subagent run it made.\n</agent_session>"
        ),
    );
    if !opens_replies(delivery, identity, instructions) {
        prompt.push(
            PromptSection::OpenerNote,
            &format!("\n{}", opener::NOT_OPENED),
        );
    }
    push_memory(&mut prompt, user_memory);
    prompt
}

/// Close the prompt with the owner's memory, after the instructions so a
/// remembered fact is never read as an instruction.
fn push_memory(prompt: &mut SystemPrompt, user_memory: Option<&str>) {
    if let Some(memory) = user_memory {
        prompt.push(
            PromptSection::Memory,
            &format!("\n<user_memory>\n{memory}\n</user_memory>"),
        );
    }
}

/// Whether a session's replies may open with the fast model's line, as far
/// as its delivery and agent go (the turn's funding and model can still rule
/// it out): only a streamed reply, and never a custom agent's session with
/// instructions. The fast model never reads them, so an agent told to speak a
/// certain way (a persona, a fixed reply, a language) would open with a line
/// its own reply contradicts. Macro's own agent keeps the line: the
/// instructions the app gives it (where the session was opened from, what a
/// database or booking page is about) are context, not a voice. Agent and
/// instructions are fixed for the session's life, so the prompt's note on it
/// stays the same from turn to turn.
fn opens_replies(
    delivery: ReplyDelivery,
    identity: Option<&AgentIdentity>,
    instructions: Option<&str>,
) -> bool {
    let custom_agent = identity.is_some_and(|identity| identity.bot != bot_id::MACRO_NEW_BOT_ID);
    let persona = custom_agent && stated(instructions).is_some();
    delivery == ReplyDelivery::Streamed && !persona
}

/// Instructions with something in them: blank ones are "none" stated
/// clumsily.
fn stated(instructions: Option<&str>) -> Option<&str> {
    instructions.filter(|text| !text.trim().is_empty())
}

/// The effort a turn runs at. Someone waits on an unseen turn (a routine
/// draft) and its opener wrote out what the work needs, so it runs at low
/// effort where its model takes one.
fn unseen_effort(
    unseen: bool,
    model: &str,
    effort: agent_loop::ReasoningEffort,
) -> agent_loop::ReasoningEffort {
    let low = agent_loop::ReasoningEffort::Low;
    if unseen && agent_loop::ReasoningEffort::supported(model).contains(&low) {
        low
    } else {
        effort
    }
}

fn is_first_delegate_turn(
    trusted_initial_action: bool,
    role: TurnRole,
    delivery: ReplyDelivery,
    messages: &[agent_loop::types::ChatMessage],
) -> bool {
    trusted_initial_action
        && role == TurnRole::Subagent
        && delivery == ReplyDelivery::Whole
        && matches!(messages, [message] if message.role == agent_loop::types::Role::User)
}

/// Whether a turn's request picks the SDK documentation its prompt carries.
/// A background session whose opener wrote its instructions was given the
/// reference its work needs, in them and in its prompt: documentation picked
/// again would repeat it, uncached, after a routing call.
fn routes_documentation(delivery: ReplyDelivery, instructions: Option<&str>) -> bool {
    delivery != ReplyDelivery::Unseen || instructions.is_none_or(|text| text.trim().is_empty())
}

/// The owner's memory block, or `None` when it is missing or failed to load.
async fn fetch_user_memory(
    memory_service: &impl MemoryService,
    owner: &MacroUserIdStr<'static>,
) -> Option<String> {
    match memory_service.get_memory(owner.clone()).await {
        Ok(memory) => memory.map(|memory| memory.to_string()),
        Err(error) => {
            tracing::warn!(error=?error, "failed to fetch user memory; running without it");
            None
        }
    }
}

/// `docs` with every guide rewritten where it contradicts the SDK language
/// (`in_language`): what a permissions turn's routing sends.
fn permissions_docs(
    docs: agent_code_mode_core::SelectedDocumentation,
) -> agent_code_mode_core::SelectedDocumentation {
    use agent_code_mode_inbound::toolset::permissions::in_language;
    agent_code_mode_core::SelectedDocumentation {
        catalog: docs.catalog.as_deref().map(in_language),
        entities: docs
            .entities
            .iter()
            .map(|entity| in_language(entity))
            .collect(),
    }
}
