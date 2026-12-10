//! The delegating agent's whole toolset: hand a task to a subagent (passive or
//! active background), stop or message a running subagent, and find or read
//! back what earlier subagents did. See [`agent_session_core::subagent_runs`].

use std::sync::Arc;

use ai_toolset::{
    AsyncTool, AsyncToolCollection, RequestContext, ServiceContext, ToolAnnotated, ToolAnnotations,
    ToolCallError, ToolResult,
};
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use agent_session_core::model::AgentSessionId;
use agent_session_core::subagent_runs::{
    DelegateCommand, SubagentMode, SubagentRun, SubagentRunError, SubagentRunSummary,
    SubagentRunTranscript, SubagentRuns, SubagentTier,
};

/// The delegating session and the runs service, fixed for its turn.
#[derive(Clone)]
pub struct SubagentToolContext {
    /// Delegation, control, search and reads.
    pub runs: Arc<dyn SubagentRuns>,
    /// The delegating session.
    pub session: AgentSessionId,
}

/// Hand one task to a subagent with the full toolset.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schemars(
    title = "Delegate",
    description = "Hand one self-contained task to a subagent. The subagent has every Macro tool (search, documents, email, channels, calendar, tasks, projects, databases, code execution, the user's connected apps) and acts as the user; you have none. Always provide a crisp 2-6 word human `title` (never a prompt sentence). Use `mode: \"active\"` for all multi-task fan-outs (2+ parallel Delegate calls), workspace scans/overviews, multi-step creation, research, bulk work, or anything >2s (returns immediately with status `running` and zero wait; you will be notified automatically when it finishes). Use `mode: \"passive\"` only for a single quick 1-step lookup. Ask for top 5-8 concise highlights (<=1,500 chars), never exhaustive dumps. Before delegating something already done in this conversation, SearchRuns for it."
)]
pub struct Delegate {
    /// Short 2-6 word human label shown in cards and the background dock.
    #[schemars(
        description = "Short 2-6 word human label describing the work (e.g. 'Draft Q3 roadmap', 'Check Q3 revenue'). Never paste instructions or a full prompt sentence."
    )]
    pub title: String,
    /// The whole task.
    #[schemars(
        description = "The complete, self-contained task: goal, every detail it needs from the conversation (names, ids, dates, constraints), and the concise output shape (top 5-8 highlights under ~1,500 chars; never ask for exhaustive lists or raw IDs)."
    )]
    pub task: String,
    /// Execution mode: active (background immediately) or passive (single quick inline beat).
    #[schemars(
        description = "Execution mode: use 'active' for all multi-task fan-outs (2+ parallel Delegate calls), workspace scans, creation, research, or anything >2s (returns immediately with zero wait); use 'passive' only for a single quick 1-step lookup/read."
    )]
    pub mode: Option<SubagentMode>,
    /// The model and reasoning-effort tier for this subagent.
    #[schemars(
        description = "Choose the model & reasoning-effort tier: 'flash' (fastest single-step lookups/reads/simple edits), 'hydrogen' (go-to default for concrete multi-tool execution, doc/task creation, structured updates, bulk fan-out), 'neon_low' (concrete multi-step work needing stronger tool precision), 'neon_medium' (rich synthesis, multi-source reports, careful audits), 'neon_high' (deepest reasoning / hardest open-ended analysis), or 'smart' (Opus — reserve ONLY for rare open-ended creative/frontier tasks). Defaults to 'hydrogen' when omitted."
    )]
    pub tier: Option<SubagentTier>,
}

impl ToolAnnotated for Delegate {
    const ANNOTATIONS: ToolAnnotations =
        ToolAnnotations::destructive("Delegate to a subagent").with_open_world();
}

#[async_trait]
impl AsyncTool<SubagentToolContext> for Delegate {
    type Output = SubagentRun;

    async fn call(
        &self,
        context: ServiceContext<SubagentToolContext>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        context
            .runs
            .delegate(DelegateCommand {
                owner: request.user_id,
                parent: context.session,
                title: self.title.clone(),
                task: self.task.clone(),
                mode: self.mode.unwrap_or_default(),
                tier: self.tier,
                cancel: request.cancel,
            })
            .await
            .map_err(tool_error)
    }
}

/// Stop a running background subagent belonging to this conversation.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schemars(
    title = "StopRun",
    description = "Stop a running background subagent belonging to this conversation. Use this when the user asks to cancel or stop a subagent run."
)]
pub struct StopRun {
    /// The run to stop.
    #[schemars(description = "The runId from Delegate or SearchRuns.")]
    pub run_id: uuid::Uuid,
}

impl ToolAnnotated for StopRun {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::destructive("Stop a subagent run");
}

#[async_trait]
impl AsyncTool<SubagentToolContext> for StopRun {
    type Output = SubagentRun;

    async fn call(
        &self,
        context: ServiceContext<SubagentToolContext>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        context
            .runs
            .stop(&request.user_id, context.session, self.run_id, false)
            .await
            .map_err(tool_error)
    }
}

/// Send follow-up instructions to an existing subagent run in this conversation.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schemars(
    title = "MessageRun",
    description = "Send a follow-up message or updated instructions to an existing subagent run in this conversation. Returns immediately with status 'running' while the subagent continues in the background, and notifies you automatically when it finishes."
)]
pub struct MessageRun {
    /// The run to message.
    #[schemars(description = "The runId from Delegate or SearchRuns.")]
    pub run_id: uuid::Uuid,
    /// Follow-up instructions for that subagent.
    #[schemars(description = "Follow-up instructions or additions for this subagent.")]
    pub message: String,
}

impl ToolAnnotated for MessageRun {
    const ANNOTATIONS: ToolAnnotations =
        ToolAnnotations::destructive("Message a subagent run").with_open_world();
}

#[async_trait]
impl AsyncTool<SubagentToolContext> for MessageRun {
    type Output = SubagentRun;

    async fn call(
        &self,
        context: ServiceContext<SubagentToolContext>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        context
            .runs
            .message(
                &request.user_id,
                context.session,
                self.run_id,
                self.message.clone(),
            )
            .await
            .map_err(tool_error)
    }
}

/// Find earlier subagent runs of this conversation.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schemars(
    title = "SearchRuns",
    description = "Search the transcripts of this conversation's earlier subagent runs (their titles, tasks, tool activity and answers). Returns the best matches with their title, task, the start of their answer and their runId. An empty query lists the latest runs."
)]
pub struct SearchRuns {
    /// Words to find.
    #[schemars(description = "Words to look for; empty lists the latest runs.")]
    pub query: String,
}

/// The runs a search found.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SearchRunsResponse {
    /// Best first.
    pub runs: Vec<SubagentRunSummary>,
}

impl ToolAnnotated for SearchRuns {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Search subagent runs");
}

#[async_trait]
impl AsyncTool<SubagentToolContext> for SearchRuns {
    type Output = SearchRunsResponse;

    async fn call(
        &self,
        context: ServiceContext<SubagentToolContext>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        let runs = context
            .runs
            .search(&request.user_id, context.session, &self.query)
            .await
            .map_err(tool_error)?;
        Ok(SearchRunsResponse { runs })
    }
}

/// Read one earlier subagent run whole.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schemars(
    title = "ReadRun",
    description = "Read one of this conversation's subagent runs whole: its task, every tool call and result, and its answer. Use it when a run's answer left out something you now need."
)]
pub struct ReadRun {
    /// The run to read.
    #[schemars(description = "The runId from Delegate or SearchRuns.")]
    pub run_id: uuid::Uuid,
}

impl ToolAnnotated for ReadRun {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Read a subagent run");
}

#[async_trait]
impl AsyncTool<SubagentToolContext> for ReadRun {
    type Output = SubagentRunTranscript;

    async fn call(
        &self,
        context: ServiceContext<SubagentToolContext>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        context
            .runs
            .read(&request.user_id, context.session, self.run_id)
            .await
            .map_err(tool_error)
    }
}

fn tool_error(error: SubagentRunError) -> ToolCallError {
    ToolCallError {
        description: error.to_string(),
        internal_error: anyhow::anyhow!("{error}"),
    }
}

/// The delegating agent's tools, in a fixed order so its prompt prefix stays
/// the same for the whole session.
pub fn subagent_toolset() -> AsyncToolCollection<SubagentToolContext> {
    AsyncToolCollection::new()
        .add_tool::<Delegate, SubagentToolContext>()
        .add_tool::<StopRun, SubagentToolContext>()
        .add_tool::<MessageRun, SubagentToolContext>()
        .add_tool::<SearchRuns, SubagentToolContext>()
        .add_tool::<ReadRun, SubagentToolContext>()
}
