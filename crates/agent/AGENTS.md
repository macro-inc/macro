# agent

## What it is

Part of AI: the model-agnostic turn runner every AI surface in the product
builds on — agent sessions, document AI, and background AI features all
run a turn through this crate's loop, with a shared model/speed vocabulary
and usage metering.

## Start here

- `src/agent_loop.rs`: `AgentLoop`/`Session` — runs a turn, dispatches tool
  calls, loops until a final response.
- `src/model/`: provider adapters (`anthropic.rs`, `openai.rs`, `gemini.rs`)
  behind `model/router.rs` (the Gemini client's host is
  `macro_service_urls`' `GoogleGenerativeAiApiUrl`, so a local stack can
  point it at `crates/model_emulator`), plus `predefined_model.rs`/`speed.rs` (the
  product-facing model/speed vocabulary) and `metering.rs` (usage recording
  hook into `ai_usage`).
- `AgentLoop::with_streamed_tool_calls` opts hosts into early tool-call
  announcements and argument deltas; the accumulator persists only final calls.
  When an invalid-call retry throws a reply away, its announced calls never
  finish and the stream sends `ToolCallDropped` for each.
- `src/text_tool_call.rs`: a reply that only writes a tool call as text
  (Gemini's `call:default_api:...` line) is asked again with feedback, at most
  `MAX_TEXT_TOOL_CALL_RETRIES` times a run
  (`StreamBridge::handle_model_turn_finished`). The stream holds back any line
  that could start such a call until it can tell, so a retried call never
  reaches the reader; past the budget the reply stands.
- `src/system_prompt.rs`: `SystemPrompt`, built from named `PromptSection`s
  in a shared and a per-session part; every model call records each
  section's bytes and hash (and those of text the turn sends elsewhere, such as
  its SDK docs, through `SystemPrompt::record`) (`macro.genai.prompt.<section>.*`), plus tool
  schema and history sizes, on rig's `chat_streaming` span whatever the
  content policy (`src/telemetry.rs`).
- `src/stream.rs`: `StreamPart`/`ChatCompletionStream`, the wire shape
  callers consume.
- `src/completion.rs`: one-shot, non-looping completions (no tools).
- `src/tool_result_limit.rs`: `ToolResultLimit` cuts tool results too long for
  the model (in the hook and on replay through `to_rig_messages_limited`) and
  keeps them for the `ReadToolResult` pager tool; opt in with
  `AgentLoop::with_tool_result_limit`.
- `src/structured_output.rs`: prompted JSON generation with offline schema
  preflight and result validation; external schema references are rejected.
- `src/tool_media.rs`: promotes explicit top-level `modelMedia` results to
  bounded native PNG blocks for both tool adapters and history replay; nested
  content stays JSON and remote image URLs are rejected. Keep the public JSON
  envelope in streamed results/history while excluding pixels from model text.

## Scope

- Owns: the turn loop, provider routing/model selection, streaming parts,
  and metering integration.
- Not here: tool definitions and schemas → `ai_toolset`, `ai_tools`; usage
  pricing/billing → `ai_usage`, `ai_billing`.

## Boundaries

- Depends on: `ai_usage` (metering), `ai_toolset` (tool adapter trait),
  `attachment`, `genai_telemetry`, `prompt`, `rig-core`/`rig-agent`.
- Used by: `agent_inmem`, `ai_tools`, and most AI-surface crates that run a
  turn (directly or via `ai_tools`).

## Recipes

- Add a model: `src/model/predefined_model.rs` (enum variant) →
  `src/model/router.rs` (dispatch) → provider adapter in `src/model/` →
  pricing in `ai_usage`.
- Add a stream part / tool-call shape change: `src/stream.rs` → `src/convert.rs`
  (rig message conversion) → `src/accumulator.rs` (accumulation across chunks).

## Checks

- `cargo test -p agent` (`SQLX_OFFLINE` unset).

## Gotchas

- A `Session` lives for one turn. Before its first request it reloads the
  catalog tools the history called or loaded, reading `SearchTools`/`LoadTools`
  results through `ai_toolset::tool_search::tools_loaded_by`; change those
  response types there, not in `ai_tools`.
- `rig-core`/`rig-agent` are pinned exact versions (not workspace deps);
  bump both together and check `test-utils` feature compatibility.
- OpenAI Responses requests carry the system prompt as the first `system`
  item of `input`, never the top-level `instructions` field: gpt-6.2-sol bills
  `instructions` uncached on every call (`OpenAiResponsesModel::completion`).
- `AgentLoop::with_provider_api_key` rekeys only the loop's own model calls
  (native Anthropic/OpenAI); call it after `with_model`. Tools and
  `complete*` still use the deployment's keys.
- Rig records a streamed call's usage onto the `chat` span once per chunk,
  and the first write is the one Datadog shows. Gemini's interim chunks lack
  cache reads, so `MeteredHttpClient` strips their usage
  (`src/model/metering_http/interim_usage.rs`). Read billed Gemini usage
  from `ai_usage` if spans and billing disagree.
- Gemini 4 Neon and Carbon require their dedicated Gemini Developer API
  client. Only those IDs may use its sensitive header credential. The shared
  Gemini client serves every other `google/gemini-*` model.
- Every Gemini turn replays thought signatures through one path
  (`src/model/gemini_replay.rs`, `AgentLoop::with_gemini_replay`): the
  transport strips signatures before Rig parses a response, records them with
  the original part boundaries, and restores them on later requests by
  matching each model message's visible content. A response Rig rolls back
  to a call it can't run (an unknown or unloaded tool) is sent cut after that
  call, so the turn's own requests also match each response cut after each of
  its calls; the cuts are never saved, and such a turn saves no state (the
  transcript drops the rolled-back calls), so later turns send it unsigned.
  Replay fails open: a message
  without matching state goes unsigned. Only a tool call whose response lost
  its signatures is held back, since Gemini rejects the request that returns
  its result.
- `MeteredHttpClient` logs every provider response that means Macro's
  account is suspended or out of credit (`genai_telemetry::provider_account`),
  which pages on-call. A client rekeyed for an agent's own key is built
  `with_agent_api_key()` so its billing failures never do.

## Related

- Rules: `.agents/rules/rust/architecture.md` · Skill: `upgrade-model`

Canvas native image results remain native through tool output and history replay.
Compatible Chat Completions provider requests omit those unsupported tool images
with an explicit explanation; they never stringify encoded pixels into prompts.
Model-request telemetry records native image counts without requiring content
capture; image pixels remain excluded by genai_telemetry.
