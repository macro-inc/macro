# agent

The model-agnostic turn runner under every AI surface: `AgentLoop`/`Session`,
the model and speed vocabulary (`src/model/`), stream parts and usage metering.
Add or change models with the `upgrade-model` skill; pricing is in `ai_usage`.

## Gotchas

- A `Session` lives one turn and reloads catalog tools the history loaded via
  `ai_toolset::tool_search::tools_loaded_by`; change those response types there.
- `rig-core`/`rig-agent` are pinned exact versions; bump both together and
  check the `test-utils` feature.
- OpenAI Responses requests carry the system prompt as the first `system` input
  item, never `instructions`, which some models bill uncached every call.
- `AgentLoop::with_provider_api_key` rekeys only the loop's own model calls;
  call it after `with_model`. A client rekeyed for an agent's own key is built
  `with_agent_api_key()` so its billing failures don't page on-call.
- Gemini interim chunks lack cache reads, so `MeteredHttpClient` strips their
  usage (`src/model/metering_http/interim_usage.rs`); trust `ai_usage` over
  spans for billed Gemini usage.
- Cache-miss diagnosis fields go only to Anthropic's and OpenAI's own hosts
  and never change caching (`src/model/metering_http/prompt_cache.rs`).
- Gemini thought signatures replay through one path
  (`src/model/gemini_replay.rs`), matched by visible content. Replay fails open
  (unsigned), except a tool call whose response lost its signatures is held
  back.
- The dedicated Gemini Developer API client and its sensitive header credential
  serve only the models that require it; every other `google/gemini-*` model
  uses the shared client.
- Gemini's host is `GoogleGenerativeAiApiUrl`, so a local stack can point it at
  `crates/testing/model_emulator`.
- With `with_streamed_tool_calls`, calls a retry discards end with
  `ToolCallDropped`; only final calls are persisted.
- Native image results stay native through tool output and history; providers
  that can't take them get an explanation, never encoded pixels in text;
  telemetry records counts only.
- Transient tool images (`ai_toolset::transient_media`) reach the model only in
  the live call; stored results keep `imagesShownOnce`, and replayed results say
  they are not kept (`src/convert.rs`).
- Replayed history names MCP calls `mcp__<service>__<tool>`
  (`types::mcp_tool_name`), never bare: Gemini reading undeclared names writes
  calls as text (`call:default_api:ExecuteCode{...}`) or invents tools.
- A reply writing a tool call as text without calling is retried up to
  `MAX_TEXT_TOOL_CALL_RETRIES` times (`src/text_tool_call.rs`); the stream holds
  such lines back. Gemini replay counts prompts past saved history as current.
- Accepted rounds emit `StreamPart::ModelRound` with replayable reasoning
  (OpenAI encrypted, Anthropic signed). `to_rig_messages_replaying` splits by
  tool-call count and replays only to the same model (`src/assistant_rounds.rs`);
  Gemini emits none.
