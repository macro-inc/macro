# agent

## What it is

The model-agnostic turn runner every AI surface builds on (agent sessions,
document AI, background AI features): one loop, a shared model and speed
vocabulary, streaming parts, and usage metering.

## Start here

- `src/agent_loop.rs`: `AgentLoop`/`Session`; runs a turn, dispatches tool
  calls, loops until a final response.
- `src/model/router.rs`: dispatch to provider adapters (`anthropic.rs`,
  `openai.rs`, `gemini.rs` in `src/model/`); `src/model/predefined_model.rs` and
  `src/model/speed.rs`: the product vocabulary; `src/model/metering.rs`: usage.
- `src/system_prompt.rs`: `SystemPrompt` from named `PromptSection`s; per-section
  sizes and hashes go on the `chat_streaming` span (`src/telemetry.rs`).
- `src/stream.rs`: `StreamPart`/`ChatCompletionStream`, what callers consume.
- `src/completion.rs` (one-shot completions), `src/structured_output.rs`
  (validated JSON), `src/tool_result_limit.rs` (oversized results, paged by
  `ReadToolResult`), `src/tool_media.rs` (`modelMedia` → native PNG blocks).

## Scope

- Not here: tool definitions and schemas → `ai_toolset`, `ai_tools`; pricing and
  billing → `ai_usage`, `ai_billing`.

## Boundaries

- Depends on: `ai_usage`, `ai_toolset`, `attachment`, `genai_telemetry`,
  `prompt`, `rig-core`/`rig-agent`.
- Used by: `agent_inmem`, `ai_tools`, and most crates that run a turn.

## Recipes

- Add a model: `src/model/predefined_model.rs` → `src/model/router.rs` →
  provider adapter in `src/model/` → pricing in `ai_usage` (`upgrade-model`
  skill for changing defaults).
- Change a stream part or tool-call shape: `src/stream.rs` → `src/convert.rs`
  → `src/accumulator.rs`.

## Checks

- `cargo test -p agent` (`SQLX_OFFLINE` unset).

## Gotchas

- A `Session` lives one turn and reloads catalog tools the history loaded via
  `ai_toolset::tool_search::tools_loaded_by`; change those response types there.
- `rig-core`/`rig-agent` are pinned exact versions; bump both together and check
  the `test-utils` feature.
- OpenAI Responses requests carry the system prompt as the first `system` input
  item, never `instructions`, which some models bill uncached every call.
- `AgentLoop::with_provider_api_key` rekeys only the loop's own model calls;
  call it after `with_model`. A client rekeyed for an agent's own key is built
  `with_agent_api_key()` so its billing failures don't page on-call.
- Gemini interim chunks lack cache reads, so `MeteredHttpClient` strips their
  usage (`src/model/metering_http/interim_usage.rs`); trust `ai_usage` over
  spans for billed Gemini usage.
- Gemini thought signatures replay through one path
  (`src/model/gemini_replay.rs`), matched by visible content; replay fails open
  (unsigned), except a tool call whose response lost its signatures is held back.
- The dedicated Gemini Developer API client and its sensitive header credential
  serve only the models that require it; every other `google/gemini-*` model
  uses the shared client.
- Gemini's host is `macro_service_urls`' `GoogleGenerativeAiApiUrl`, so a local
  stack can point it at `crates/model_emulator`.
- With `with_streamed_tool_calls`, calls a retry discards end with
  `ToolCallDropped`; only final calls are persisted.
- Native image results stay native through tool output and history; providers
  that can't take them get an explanation, never encoded pixels in text, and
  telemetry records counts, never pixels.

## Related

- Rules: `.agents/rules/rust/architecture.md` · Skill: `upgrade-model`
