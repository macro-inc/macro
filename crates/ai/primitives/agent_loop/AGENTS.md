# agent

The model-agnostic turn runner under every AI surface: `AgentLoop`/`Session`,
the model and speed vocabulary (`src/model/`), stream parts and usage metering.
Add or change models with the `upgrade-model` skill; pricing is in `ai_usage`.

## Gotchas

- A `Session` lives one turn and reloads catalog tools via
  `ai_toolset::tool_search::tools_loaded_by`; change those response types there.
- In on-demand sessions (catalog non-empty, or `SearchTools`/`LoadTools` eager),
  `tools` never holds catalog tools: every provider declares fixed
  `CallLoadedTool` (`src/loaded_tool_call.rs`, fails closed on bad schemas), and
  `src/model/fixed_tools.rs` rewrites loaded calls live and replayed. Eager-only
  sessions send requests unchanged; streams still report the loaded tool name.
- `rig-core`/`rig-agent` are pinned exact versions; bump both together and
  check the `test-utils` feature.
- OpenAI Responses sends the system prompt as the first `system` input item,
  never `instructions` (billed uncached on some models).
- `AgentLoop::with_provider_api_key` rekeys only the loop's own model calls;
  call it after `with_model`. The router applies `with_agent_api_key()` for
  Anthropic and OpenAI so billing errors don't page on-call.
- Gemini interim chunks lack cache reads, so `MeteredHttpClient` strips their
  usage (`src/model/metering_http/interim_usage.rs`); trust `ai_usage` over
  spans for billed Gemini usage.
- Cache-miss diagnosis fields go only to Anthropic's and OpenAI's own hosts
  and never change caching (`src/model/metering_http/prompt_cache.rs`).
- Gemini thought signatures replay through `src/model/gemini_replay.rs`, matched
  by visible content. Replay fails open (unsigned), except a tool call whose
  response lost signatures is held back.
- The dedicated Gemini Developer API client and its sensitive header credential
  serve only the models that require it; other `google/gemini-*` use the shared
  client. Host is `GoogleGenerativeAiApiUrl` (for `model_emulator`).
- With `with_streamed_tool_calls`, calls discarded by retry end with
  `ToolCallDropped`; only final calls are persisted.
- Native image results stay native through tool output and history; unsupported
  providers get an explanation (never encoded pixels), and telemetry logs counts.
- Transient tool images (`ai_toolset::transient_media`) reach the model only
  live; stored/streamed results keep `imagesShownOnce`, and replay explains
  images are not kept (`src/convert.rs`).
- Replayed history names every MCP call `mcp__<service>__<tool>`
  (`types::mcp_tool_name`) before `FixedToolsModel` rewrites loaded calls to
  `CallLoadedTool` (keeping the mangled `name`); eager MCP calls keep it
  directly. Never send bare names (Gemini writes calls as text).
- A text-only tool call is retried with feedback up to
  `MAX_TEXT_TOOL_CALL_RETRIES` times (`src/text_tool_call.rs`); the stream
  holds such lines back. Gemini replay treats post-history prompts as current.
