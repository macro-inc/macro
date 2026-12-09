# agent

The model-agnostic turn runner under every AI surface: `AgentLoop`/`Session`,
the model and speed vocabulary (`src/model/`), stream parts and usage metering.
Add or change models with the `upgrade-model` skill; pricing is in `ai_usage`.

## Gotchas

- A `Session` lives one turn and reloads catalog tools via
  `ai_toolset::tool_search::tools_loaded_by`; change those response types there.
- In on-demand sessions (catalog non-empty, or `SearchTools`/`LoadTools` eager),
  `tools` stays fixed: every provider declares `CallLoadedTool`
  (`src/loaded_tool_call.rs`, fail-closed) and `src/model/fixed_tools.rs`
  rewrites loaded calls live/replayed; streams still emit the loaded tool name.
- `rig-core`/`rig-agent` are pinned exact versions; bump both and check `test-utils`.
- OpenAI Responses sends the system prompt as the first `system` input item,
  never `instructions` (billed uncached on some models).
- `AgentLoop::with_provider_api_key` rekeys only the loop's calls (call after
  `with_model`). The router uses `with_agent_api_key()` on Anthropic/OpenAI.
- Gemini interim chunks lack cache reads, so `MeteredHttpClient` strips their
  usage (`src/model/metering_http/interim_usage.rs`); trust `ai_usage` for billing.
- Cache-miss diagnosis fields go only to Anthropic/OpenAI hosts and never
  change caching (`src/model/metering_http/prompt_cache.rs`).
- Gemini thought signatures replay via `src/model/gemini_replay.rs`, matched by
  visible content; fails open, except calls whose response lost signatures.
- Dedicated Gemini Developer API client/credential serves only models requiring
  it; other `google/gemini-*` use shared client (`GoogleGenerativeAiApiUrl`).
- With `with_streamed_tool_calls`, retried calls emit `ToolCallDropped`; only
  final calls are persisted.
- Native image results stay native through tool output and history; unsupported
  providers get an explanation (never pixels), and telemetry logs counts only.
- Transient tool images (`ai_toolset::transient_media`) reach the model live
  only; stored results keep `imagesShownOnce`, replay notes omission (`src/convert.rs`).
- Replayed history names MCP calls `mcp__<service>__<tool>` (`types::mcp_tool_name`)
  before `FixedToolsModel` wraps loaded calls in `CallLoadedTool`; never bare.
- Text-only tool calls retry up to `MAX_TEXT_TOOL_CALL_RETRIES`
  (`src/text_tool_call.rs`); stream holds them back. Gemini treats post-history
  prompts as current.
- Accepted rounds emit `StreamPart::ModelRound` with replayable reasoning
  (OpenAI encrypted, Anthropic signed); `to_rig_messages_replaying` replays only
  to the same model (`src/assistant_rounds.rs`); Gemini emits none.
