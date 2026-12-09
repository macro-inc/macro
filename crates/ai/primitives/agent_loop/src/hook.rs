/// A [`rig_agent::agent::AgentHook`] that bridges rig lifecycle events into
/// [`StreamPart`] items sent through a channel.
use crate::AgentError;
use crate::stream::{McpInfo, StreamPart, ToolCall, ToolCallStart, ToolResponse, Usage};
use crate::text_tool_call::{TextCallGuard, is_text_tool_call};
use crate::tool_result_limit::ToolResultLimit;
use ai_toolset::{SearchableTool, ToolInfo};
use genai_telemetry::{GenAiSpanExt as _, attr, current_span_is_named};
use rig_agent::agent::hook::{
    AgentHook, HookContext, InvalidToolCallAction, InvalidToolCallContext, ModelTurnAction,
    ModelTurnFinished, ObservationAction, StreamResponseFinish, TextDelta, ToolCallAction,
    ToolCallDelta, ToolResultAction, ToolResultEvent,
};
use rig_agent::tool::ToolOutput;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Resolves a tool name to its routing [`ToolInfo`] via the session's toolset.
///
/// rig only hands the hook a tool's (mangled) name, so this closure lets the
/// bridge ask the authoritative source — [`ai_toolset::ToolSet::routing_description`]
/// — whether a call is an external/MCP tool and recover its service, original
/// name, and display name. Returns `None` for native tools.
pub type ToolRouter = Arc<dyn Fn(&str) -> Option<ToolInfo> + Send + Sync>;

/// Registers tools loaded on demand (via `SearchTools`) with the live tool
/// server so they are advertised and callable on the next turn.
///
/// Built by the agent layer (which captures the tool-server handle and the
/// session's context); context-erased so the bridge stays generic-free.
pub type RegisterFn =
    Arc<dyn Fn(Vec<SearchableTool>) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

/// A user tool the model called, as the host's [`UserToolFinisher`] sees it.
///
/// A user tool (`ai_toolset::UserTool`) answers `"PendingUserExecution"` and
/// does nothing: the host is meant to finish it - let the user review the
/// call, then execute or reject it. Chat does that after the turn, over HTTP;
/// a host that can reach its user mid-turn does it here, before the model
/// reads the result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingUserTool {
    /// The tool's name as the toolset knows it.
    pub tool_name: String,
    /// The call's id as the stream reported it ([`ToolCall::id`]): the
    /// provider's, or rig's correlation id when the provider gave none. The
    /// id the host's transcript shows the call under.
    pub tool_call_id: String,
    /// The arguments the model called the tool with.
    pub args: serde_json::Value,
}

/// What a finished user tool comes back as, in place of the pending answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FinishedUserTool {
    /// The tool's own result (`UserToolResponse<T>` as JSON: the user's
    /// action, or their rejection).
    Result(serde_json::Value),
    /// Finishing failed; the description is what the model reads.
    Error(String),
}

/// Finishes a user tool inside the turn. Returns `None` to leave the pending
/// answer as it is - the host will finish the call some other way, or not at
/// all. Context-erased for the same reason as [`RegisterFn`].
pub type UserToolFinisher = Arc<
    dyn Fn(PendingUserTool) -> Pin<Box<dyn Future<Output = Option<FinishedUserTool>> + Send>>
        + Send
        + Sync,
>;

/// Which call loaded which catalog tools this session, in load order.
///
/// The Anthropic request planner references a loaded tool from the result of
/// the call that loaded it, so loading never changes the request's `tools`.
#[derive(Clone, Default)]
pub struct ToolLoads(Arc<Mutex<Vec<Load>>>);

/// One call's loading of catalog tools.
struct Load {
    call: LoadingCall,
    tools: Vec<String>,
}

/// A call as the history shows it. Rig hands a tool's result hook no provider
/// call id, so an executed call is known by its name and arguments; an invalid
/// one arrives with its id.
#[derive(Clone, Debug, PartialEq)]
enum LoadingCall {
    Id(String),
    Arguments {
        tool_name: String,
        arguments: serde_json::Value,
    },
}

impl ToolLoads {
    fn record(&self, call: LoadingCall, tools: &[SearchableTool]) {
        self.0.lock().expect("tool_loads poisoned").push(Load {
            call,
            tools: tools.iter().map(|tool| tool.name.clone()).collect(),
        });
    }

    /// Records that the call `call_id` loaded `tools`, as an earlier turn's
    /// history shows it.
    pub(crate) fn record_call(&self, call_id: &str, tools: &[SearchableTool]) {
        self.record(LoadingCall::Id(call_id.to_owned()), tools);
    }

    /// The tools `call` loaded.
    pub(crate) fn loaded_by(&self, call: &rig_core::message::ToolCall) -> Vec<String> {
        self.0
            .lock()
            .expect("tool_loads poisoned")
            .iter()
            .filter(|load| match &load.call {
                LoadingCall::Id(id) => *id == call.id,
                LoadingCall::Arguments {
                    tool_name,
                    arguments,
                } => *tool_name == call.function.name && *arguments == call.function.arguments,
            })
            .flat_map(|load| load.tools.iter().cloned())
            .collect()
    }

    /// Every tool loaded this session.
    pub(crate) fn loaded(&self) -> Vec<String> {
        self.0
            .lock()
            .expect("tool_loads poisoned")
            .iter()
            .flat_map(|load| load.tools.iter().cloned())
            .collect()
    }
}

/// Everything the session hands the stream bridge besides the request context.
#[derive(Clone)]
pub struct BridgeInputs {
    /// Resolves tool names to their MCP routing info.
    pub routing: ToolRouter,
    /// Tools `SearchTools` asked to load, awaiting registration.
    pub loaded_buffer: Arc<Mutex<Vec<SearchableTool>>>,
    /// Registers loaded tools with the live tool server.
    pub register_loaded: RegisterFn,
    /// Records which result loaded which tools.
    pub tool_loads: ToolLoads,
    /// Finishes user tools mid-turn, when the host can.
    pub user_tool_finisher: Option<UserToolFinisher>,
    /// Cuts results too long for the model to read whole, when the host
    /// offers [`crate::ReadToolResult`] to page through them.
    pub result_limit: Option<ToolResultLimit>,
    /// Report tool calls while the model is still writing them (see
    /// [`StreamPart::ToolCallStarted`]).
    pub stream_tool_calls: bool,
    /// Holds back a Gemini tool call whose response lost its signatures.
    pub gemini_replay: Option<crate::GeminiReplaySession>,
    /// The model each accepted round is reported for as a
    /// [`StreamPart::ModelRound`]; `None` reports none (Gemini replays
    /// through [`crate::GeminiReplay`] instead).
    pub round_model: Option<String>,
}

/// A call announced from its first argument delta and not yet finished.
struct StartedCall {
    /// rig's correlation id, shared by the call's deltas and (for every
    /// provider rig ships) the finished call.
    internal_call_id: String,
    /// The id the announcement went out under.
    id: String,
}

/// The ids streamed calls were announced under, so the finished call and its
/// result are reported under the same one.
#[derive(Default)]
struct StreamedCalls {
    started: Vec<StartedCall>,
    /// Finished calls awaiting their result: rig's internal id to the id the
    /// call was reported under.
    finished: HashMap<String, String>,
}

/// The answer a user tool gives when it has not been finished.
const PENDING_USER_EXECUTION: &str = "PendingUserExecution";

static CANCELLED_REASON: &str = "user cancelled";

/// Retries per run for tool calls to names that exist nowhere, not even the
/// searchable catalog (see [`StreamBridge::handle_invalid_tool_call`]). Bounds
/// a model that keeps hallucinating names; past it the run fails with
/// `UnknownToolCall`, as it did before recovery existed. Calls that auto-load
/// a catalog tool don't count: they are bounded by multi-turn depth, which
/// every retry consumes.
pub(crate) const MAX_UNKNOWN_TOOL_CALL_RETRIES: usize = 2;

/// The retry budget handed to rig. rig counts every retry against one budget
/// for the whole run, auto-loads included, so the bridge owns the budget (see
/// [`MAX_UNKNOWN_TOOL_CALL_RETRIES`]) and rig's must never run out first.
pub(crate) const RIG_INVALID_TOOL_CALL_RETRIES: usize = usize::MAX;

/// Times per run the model is asked again after it wrote a tool call as
/// reply text instead of calling the tool (see
/// [`StreamBridge::handle_model_turn_finished`]). Past it the reply stands,
/// as it did before.
pub(crate) const MAX_TEXT_TOOL_CALL_RETRIES: usize = 2;

/// What the model reads after writing a tool call as text.
const TEXT_TOOL_CALL_FEEDBACK: &str = "You wrote a tool call as text in your reply, so no tool \
     ran and nothing happened. Call the tool through function calling instead, never as \
     text.";

/// Sends [`StreamPart`] items through an unbounded channel as the RIG agentic
/// loop produces events.
#[derive(Clone)]
pub struct StreamBridge {
    tx: mpsc::UnboundedSender<Result<StreamPart, AgentError>>,
    routing: ToolRouter,
    /// Tools the `SearchTools` tool asked to load this turn, awaiting
    /// registration. Drained in [`Self::on_tool_result`].
    loaded_buffer: Arc<Mutex<Vec<SearchableTool>>>,
    /// Registers drained tools with the live tool server.
    register_loaded: RegisterFn,
    /// Records which result loaded which tools.
    tool_loads: ToolLoads,
    /// The session's full searchable catalog. Read by
    /// [`Self::on_invalid_tool_call`] to recover calls to tools the model
    /// discovered but never loaded.
    searchable_catalog: Arc<Vec<SearchableTool>>,
    /// Retries spent this run on names not in the catalog; capped at
    /// [`MAX_UNKNOWN_TOOL_CALL_RETRIES`].
    unknown_tool_call_retries: Arc<AtomicUsize>,
    /// Finishes a user tool's pending answer before the model reads it, on
    /// hosts that can reach the user mid-turn (see [`UserToolFinisher`]).
    user_tool_finisher: Option<UserToolFinisher>,
    /// Calls announced before they finished; `None` when the loop does not
    /// stream tool calls.
    streamed: Option<Arc<Mutex<StreamedCalls>>>,
    /// Cuts results too long for the model to read whole.
    result_limit: Option<ToolResultLimit>,
    /// the user has requested the stream stop
    cancel: CancellationToken,
    /// The provider's id for each call, by rig's correlation id, for
    /// providers whose calls carry no separate `call_id` (Anthropic). The
    /// stream reports a call under the id the model saw, so a replayed
    /// history repeats it and the provider's prompt cache still matches.
    provider_ids: Arc<Mutex<HashMap<String, String>>>,
    gemini_replay: Option<crate::GeminiReplaySession>,
    /// See [`BridgeInputs::round_model`].
    round_model: Option<String>,
    /// Holds back reply text that may be a tool call written as text.
    text_calls: Arc<Mutex<TextCallGuard>>,
    /// Retries spent this run on tool calls written as text; capped at
    /// [`MAX_TEXT_TOOL_CALL_RETRIES`].
    text_call_retries: Arc<AtomicUsize>,
}

impl StreamBridge {
    /// Create a bridge and its receiving half.
    ///
    /// `inputs.routing` resolves tool names to [`ToolInfo`] so MCP calls can be
    /// tagged as such (see [`ToolRouter`]). `loaded_buffer` / `register_loaded`
    /// power on-demand tool loading: `SearchTools` pushes matches into the
    /// buffer, and the bridge registers them after the tool result, before the
    /// next turn (see [`Self::on_tool_result`]).
    pub fn channel(
        inputs: BridgeInputs,
        searchable_catalog: Arc<Vec<SearchableTool>>,
        cancel: CancellationToken,
    ) -> (
        Self,
        mpsc::UnboundedReceiver<Result<StreamPart, AgentError>>,
    ) {
        let BridgeInputs {
            routing,
            loaded_buffer,
            register_loaded,
            tool_loads,
            user_tool_finisher,
            stream_tool_calls,
            result_limit,
            gemini_replay,
            round_model,
        } = inputs;
        let (tx, rx) = mpsc::unbounded_channel();
        (
            Self {
                tx,
                routing,
                loaded_buffer,
                register_loaded,
                tool_loads,
                searchable_catalog,
                unknown_tool_call_retries: Arc::default(),
                user_tool_finisher,
                streamed: stream_tool_calls.then(Arc::default),
                result_limit,
                cancel,
                provider_ids: Arc::default(),
                gemini_replay,
                round_model,
                text_calls: Arc::default(),
                text_call_retries: Arc::default(),
            },
            rx,
        )
    }

    /// Clone the sending half of the bridge's channel.
    ///
    /// Lets the stream driver push parts derived from rig stream items
    /// (buffered thinking, usage, errors) into the same ordered channel the
    /// lifecycle hooks send through, so all parts share one FIFO order.
    pub(crate) fn sender(&self) -> mpsc::UnboundedSender<Result<StreamPart, AgentError>> {
        self.tx.clone()
    }
}

/// The model-visible presentation of a tool result as a single JSON value,
/// mirroring what the pre-0.41 string-based hook saw: our adapters return
/// structured JSON on success, so a JSON content block yields its value and
/// plain text is tried as JSON for compatibility.
fn presentation_json(presentation: &ToolOutput) -> Option<serde_json::Value> {
    crate::tool_media::result_json(presentation)
}

/// Whether a tool's JSON result is a user tool's unfinished answer.
fn is_pending_user_execution(json: &serde_json::Value) -> bool {
    json.as_str() == Some(PENDING_USER_EXECUTION)
}

/// The hook bodies, as inherent methods so tests can exercise them directly:
/// rig's [`HookContext`] has no public constructor, so the [`AgentHook`] impl
/// below is a thin delegation layer over these.
impl StreamBridge {
    pub(crate) fn handle_text_delta(&self, delta: &str) -> ObservationAction {
        let text = self
            .text_calls
            .lock()
            .expect("text_calls poisoned")
            .push(delta);
        self.send_text(text);
        if self.cancel.is_cancelled() {
            ObservationAction::stop(CANCELLED_REASON)
        } else {
            ObservationAction::Continue
        }
    }

    fn send_text(&self, text: String) {
        if !text.is_empty() {
            let _ = self.tx.send(Ok(StreamPart::Content(text)));
        }
    }

    /// Ask the model again when its reply wrote a tool call as text and
    /// called nothing, instead of ending the turn on it: the reader would get
    /// the call's text as the answer, and no tool would run. The held text is
    /// dropped, so the reader never sees it. Any other reply is kept, and the
    /// text held back while it could have been a call is passed on.
    pub(crate) fn handle_model_turn_finished(
        &self,
        content: &rig_core::OneOrMany<rig_core::message::AssistantContent>,
    ) -> ModelTurnAction {
        let mut guard = self.text_calls.lock().expect("text_calls poisoned");
        if is_text_tool_call(content) {
            let spent = self.text_call_retries.fetch_add(1, Ordering::Relaxed);
            if spent < MAX_TEXT_TOOL_CALL_RETRIES {
                guard.discard();
                // The turn's recorded reply now lacks text the provider
                // wrote, so its replay state could never match it.
                if let Some(replay) = &self.gemini_replay {
                    replay.discard();
                }
                tracing::warn!(
                    attempt = spent + 1,
                    "model wrote a tool call as text; asking it again"
                );
                return ModelTurnAction::retry_with_feedback(TEXT_TOOL_CALL_FEEDBACK);
            }
            tracing::warn!("model kept writing tool calls as text; keeping its reply");
        }
        // A reply that also made a real call keeps its plain text but not a
        // call line it wrote beside it, which would show after the call.
        let calls_a_tool = content
            .iter()
            .any(|part| matches!(part, rig_core::message::AssistantContent::ToolCall(_)));
        let held = if calls_a_tool {
            guard.abandon()
        } else {
            guard.flush()
        };
        drop(guard);
        // Its reasoning goes with the round, ahead of the tool calls that
        // follow it; a later turn replays it to the same model.
        if let Some(model) = &self.round_model {
            let _ = self
                .tx
                .send(Ok(StreamPart::ModelRound(crate::ModelRound::new(
                    model, content,
                ))));
        }
        self.send_text(held);
        ModelTurnAction::Continue
    }

    /// Recover a tool call the model emitted for a tool that is not advertised
    /// this turn, instead of rig's default fail-fast (which killed the whole
    /// stream and surfaced to the user as a turn that announced a tool call and
    /// then went silent).
    ///
    /// If the name exists in the searchable catalog — the model discovered it
    /// via `SearchTools` (possibly in an earlier conversation turn) but it was
    /// never loaded — load it now and ask the model to retry; the next request
    /// is rebuilt from the live tool server, so the retried call is valid. For
    /// names that exist nowhere, the retry feedback points the model at
    /// `SearchTools` instead of failing the stream on a hallucinated name,
    /// until [`MAX_UNKNOWN_TOOL_CALL_RETRIES`] is spent.
    pub(crate) async fn handle_invalid_tool_call(
        &self,
        tool_name: &str,
        tool_call_id: Option<&str>,
    ) -> Option<InvalidToolCallAction> {
        let action = self
            .recover_invalid_tool_call(tool_name, tool_call_id)
            .await;
        if matches!(action, Some(InvalidToolCallAction::Retry { .. })) {
            self.drop_started_calls();
            // Rig abandons the reply without asking whether it stands, so
            // the text guard must start the next reply afresh here.
            let held = self
                .text_calls
                .lock()
                .expect("text_calls poisoned")
                .abandon();
            self.send_text(held);
        }
        action
    }

    /// A retry throws the reply away and asks the model again, so the calls
    /// it announced never run: drop them now, rather than leave them open
    /// until the turn ends.
    fn drop_started_calls(&self) {
        let Some(streamed) = &self.streamed else {
            return;
        };
        let started =
            std::mem::take(&mut streamed.lock().expect("streamed calls poisoned").started);
        for call in started {
            let _ = self
                .tx
                .send(Ok(StreamPart::ToolCallDropped { id: call.id }));
        }
    }

    async fn recover_invalid_tool_call(
        &self,
        tool_name: &str,
        tool_call_id: Option<&str>,
    ) -> Option<InvalidToolCallAction> {
        match self
            .searchable_catalog
            .iter()
            .find(|tool| tool.name == tool_name)
        {
            Some(tool) => {
                let tools = vec![tool.clone()];
                // The retry feedback answers this call, so it loads the tool.
                if let Some(id) = tool_call_id {
                    self.tool_loads
                        .record(LoadingCall::Id(id.to_owned()), &tools);
                }
                (self.register_loaded)(tools).await;
                tracing::info!(
                    tool = %tool_name,
                    "auto-loaded searchable tool the model called without loading"
                );
                Some(InvalidToolCallAction::retry(format!(
                    "The tool `{tool_name}` exists but was not loaded when you called it. \
                     It is loaded now and its parameters are in your tool list: call it \
                     again, checking your arguments against them."
                )))
            }
            None => {
                let spent = self
                    .unknown_tool_call_retries
                    .fetch_add(1, Ordering::Relaxed);
                if spent >= MAX_UNKNOWN_TOOL_CALL_RETRIES {
                    return Some(InvalidToolCallAction::fail());
                }
                Some(InvalidToolCallAction::retry(format!(
                    "Unknown tool `{tool_name}`: no tool with that name exists in this session \
                     or its connected integrations. Use `SearchTools` to find the \
                     right tool, or continue without it."
                )))
            }
        }
    }

    fn capture_provider_id(&self, provider_id: &str, internal_call_id: &str) {
        if !provider_id.is_empty() {
            self.provider_ids
                .lock()
                .expect("provider_ids poisoned")
                .entry(internal_call_id.to_owned())
                .or_insert_with(|| provider_id.to_owned());
        }
    }

    /// The id a call is reported under: the provider's `call_id`, else the
    /// provider's own call id, else rig's correlation id.
    fn call_id(&self, tool_call_id: Option<&str>, internal_call_id: &str) -> String {
        match tool_call_id {
            Some(id) => id.to_owned(),
            None => self
                .provider_ids
                .lock()
                .expect("provider_ids poisoned")
                .get(internal_call_id)
                .cloned()
                .unwrap_or_else(|| internal_call_id.to_owned()),
        }
    }

    /// Announce a tool call on its first delta - the one that names it - and
    /// forward each argument fragment after it.
    ///
    /// The announcement uses the provider's id when available, preserving
    /// Anthropic's model-visible tool ids across replay and prompt caching.
    /// Rig's internal id correlates later deltas, execution and results.
    pub(crate) fn handle_tool_call_delta(
        &self,
        provider_id: &str,
        internal_call_id: &str,
        tool_name: Option<&str>,
        delta: &str,
    ) -> ObservationAction {
        if self.cancel.is_cancelled() {
            return ObservationAction::stop(CANCELLED_REASON);
        }
        self.capture_provider_id(provider_id, internal_call_id);
        let Some(streamed) = &self.streamed else {
            return ObservationAction::Continue;
        };
        let mut streamed = streamed.lock().expect("streamed calls poisoned");
        let known = streamed
            .started
            .iter()
            .find(|call| call.internal_call_id == internal_call_id)
            .map(|call| call.id.clone());
        let id = match (known, tool_name) {
            (Some(id), _) => id,
            (None, Some(tool_name)) => {
                let id = self.call_id(None, internal_call_id);
                streamed.started.push(StartedCall {
                    internal_call_id: internal_call_id.to_owned(),
                    id: id.clone(),
                });
                let _ = self.tx.send(Ok(StreamPart::ToolCallStarted(ToolCallStart {
                    id: id.clone(),
                    name: tool_name.to_owned(),
                    mcp: self.mcp_info(tool_name),
                })));
                id
            }
            // rig names a call before forwarding any of its arguments.
            (None, None) => return ObservationAction::Continue,
        };
        if !delta.is_empty() {
            let _ = self.tx.send(Ok(StreamPart::ToolCallArgs {
                id,
                delta: delta.to_owned(),
            }));
        }
        ObservationAction::Continue
    }

    pub(crate) fn handle_tool_call(
        &self,
        tool_name: &str,
        tool_call_id: Option<&str>,
        internal_call_id: &str,
        args: &str,
    ) -> ToolCallAction {
        if self.cancel.is_cancelled() {
            return ToolCallAction::stop(CANCELLED_REASON);
        }
        let json = serde_json::from_str(args)
            .ok()
            .filter(serde_json::Value::is_object)
            .unwrap_or_else(|| serde_json::json!({}));
        let id = self.finished_call_id(tool_call_id, internal_call_id);
        let _ = self.tx.send(Ok(StreamPart::ToolCall(ToolCall {
            id,
            name: tool_name.to_owned(),
            json,
            mcp: self.mcp_info(tool_name),
        })));
        ToolCallAction::Run
    }

    fn mcp_info(&self, tool_name: &str) -> Option<McpInfo> {
        (self.routing)(tool_name).map(|i| match i {
            ToolInfo::ExternalTool {
                service_name,
                tool_name,
                display_name,
            } => McpInfo {
                service: service_name,
                tool_name,
                display_name,
            },
        })
    }

    /// The id a finished call is reported under: the one it was announced
    /// under when it streamed, else the provider's, else rig's.
    ///
    /// Match by rig's correlation id or the provider id, never by tool name:
    /// parallel calls of the same tool can finish in a different order.
    fn finished_call_id(&self, tool_call_id: Option<&str>, internal_call_id: &str) -> String {
        let unstreamed = self.call_id(tool_call_id, internal_call_id);
        let Some(streamed) = &self.streamed else {
            return unstreamed;
        };
        let mut streamed = streamed.lock().expect("streamed calls poisoned");
        let announced = streamed
            .started
            .iter()
            .position(|call| call.internal_call_id == internal_call_id || call.id == unstreamed);
        let id = match announced {
            Some(at) => streamed.started.remove(at).id,
            None => unstreamed,
        };
        streamed
            .finished
            .insert(internal_call_id.to_owned(), id.clone());
        id
    }

    /// The id a tool result is reported under: its call's.
    fn result_id(&self, tool_call_id: Option<&str>, internal_call_id: &str) -> String {
        self.streamed
            .as_ref()
            .and_then(|streamed| {
                streamed
                    .lock()
                    .expect("streamed calls poisoned")
                    .finished
                    .remove(internal_call_id)
            })
            .unwrap_or_else(|| self.call_id(tool_call_id, internal_call_id))
    }

    pub(crate) async fn handle_tool_result(
        &self,
        tool_name: &str,
        tool_call_id: Option<&str>,
        internal_call_id: &str,
        args: &str,
        presentation: &ToolOutput,
        is_success: bool,
    ) -> ToolResultAction {
        // Register any tools `SearchTools` asked to load. This fires after the
        // tool executes and before the next turn's request is built, so loaded
        // tools are advertised + callable next turn. (The lock guard is dropped
        // before the await.)
        let pending: Vec<SearchableTool> = {
            let mut buf = self.loaded_buffer.lock().expect("loaded_buffer poisoned");
            std::mem::take(&mut *buf)
        };
        if !pending.is_empty() {
            self.tool_loads.record(
                LoadingCall::Arguments {
                    tool_name: tool_name.to_owned(),
                    arguments: serde_json::from_str(args).unwrap_or(serde_json::Value::Null),
                },
                &pending,
            );
            (self.register_loaded)(pending).await;
        }

        let id = self.result_id(tool_call_id, internal_call_id);
        let json = if is_success {
            presentation_json(presentation)
        } else {
            None
        };

        // A user tool's pending answer is finished here when the host can:
        // the user reviews the call while the turn waits, and the model reads
        // what they decided instead of a "pending" it would take for success.
        if let Some(finisher) = &self.user_tool_finisher
            && json.as_ref().is_some_and(is_pending_user_execution)
        {
            let call = PendingUserTool {
                tool_name: tool_name.to_owned(),
                tool_call_id: id.clone(),
                args: serde_json::from_str(args).unwrap_or(serde_json::Value::Null),
            };
            match finisher(call).await {
                Some(FinishedUserTool::Result(result)) => {
                    let _ = self
                        .tx
                        .send(Ok(StreamPart::ToolResponse(ToolResponse::Json {
                            id,
                            json: result.clone(),
                            name: tool_name.to_owned(),
                        })));
                    return ToolResultAction::Rewrite(ToolOutput::json(result));
                }
                Some(FinishedUserTool::Error(description)) => {
                    let _ = self.tx.send(Ok(StreamPart::ToolResponse(ToolResponse::Err {
                        id,
                        name: tool_name.to_owned(),
                        description: description.clone(),
                    })));
                    return ToolResultAction::rewrite(description);
                }
                None => {}
            }
        }

        // The stream carries the whole result; only the model's copy is cut.
        // Images reach the model as images and are never cut as text.
        let rendered = presentation.render();
        let view = self
            .result_limit
            .as_ref()
            .filter(|_| {
                json.as_ref()
                    .is_none_or(|json| json.get("modelMedia").is_none())
            })
            .and_then(|limit| limit.view(&id, &rendered));
        record_result_size(rendered.len(), view.is_some());
        let response = if let Some(json) = json {
            ToolResponse::Json {
                id,
                json,
                name: tool_name.to_owned(),
            }
        } else {
            ToolResponse::Err {
                id,
                name: tool_name.to_owned(),
                description: presentation.render(),
            }
        };
        let _ = self.tx.send(Ok(StreamPart::ToolResponse(response)));
        view.map_or(ToolResultAction::Keep, ToolResultAction::rewrite)
    }

    pub(crate) fn handle_usage(&self, usage: rig_core::completion::Usage) -> ObservationAction {
        let _ = self.tx.send(Ok(StreamPart::Usage(Usage {
            input_tokens: usage.input_tokens,
            output_tokens: usage.output_tokens,
        })));
        ObservationAction::Continue
    }
}

/// Record how large a tool's result was and whether the model read only its
/// beginning, on the `execute_tool` span rig runs the call in. Sizes, not
/// content: recorded whatever the content policy.
fn record_result_size(bytes: usize, cut_for_model: bool) {
    if !current_span_is_named(attr::span_name::EXECUTE_TOOL) {
        return;
    }
    let span = tracing::Span::current();
    span.set_u64(attr::MACRO_TOOL_RESULT_BYTES, bytes as u64);
    span.set_bool(attr::MACRO_TOOL_RESULT_CUT, cut_for_model);
}

impl AgentHook for StreamBridge {
    async fn on_text_delta(&self, _ctx: &HookContext, event: TextDelta<'_>) -> ObservationAction {
        self.handle_text_delta(event.delta)
    }

    async fn on_model_turn_finished(
        &self,
        _ctx: &HookContext,
        event: ModelTurnFinished<'_>,
    ) -> ModelTurnAction {
        self.handle_model_turn_finished(event.content)
    }

    async fn on_tool_call_delta(
        &self,
        _ctx: &HookContext,
        event: ToolCallDelta<'_>,
    ) -> ObservationAction {
        self.handle_tool_call_delta(
            event.tool_call_id,
            event.internal_call_id,
            event.tool_name,
            event.delta,
        )
    }

    async fn on_invalid_tool_call(
        &self,
        _ctx: &HookContext,
        event: &InvalidToolCallContext,
    ) -> Option<InvalidToolCallAction> {
        self.handle_invalid_tool_call(&event.tool_name, event.tool_call_id.as_deref())
            .await
    }

    async fn on_tool_call(
        &self,
        _ctx: &HookContext,
        event: rig_agent::agent::hook::ToolCall<'_>,
    ) -> ToolCallAction {
        if let Some(replay) = &self.gemini_replay
            && (self.cancel.is_cancelled()
                || replay.blocks_tool_call(event.tool_call_id, event.tool_name, event.args))
        {
            return ToolCallAction::stop("Gemini tool replay state is incomplete");
        }
        self.handle_tool_call(
            event.tool_name,
            event.tool_call_id,
            event.internal_call_id,
            event.args,
        )
    }

    async fn on_tool_result(
        &self,
        _ctx: &HookContext,
        event: ToolResultEvent<'_>,
    ) -> ToolResultAction {
        self.handle_tool_result(
            event.tool_name,
            event.tool_call_id,
            event.internal_call_id,
            event.args,
            event.presentation,
            event.raw_result.is_success(),
        )
        .await
    }

    async fn on_stream_response_finish(
        &self,
        _ctx: &HookContext,
        event: StreamResponseFinish<'_>,
    ) -> ObservationAction {
        self.handle_usage(event.usage)
    }
}
