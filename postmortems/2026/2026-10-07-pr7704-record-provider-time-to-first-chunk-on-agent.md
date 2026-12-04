---
pr: 7704
title: "fix(agent): record provider time to first chunk on agent-session turns"
date: 2026-10-07
area: "agent"
crates:
  - "agent"
paths:
  - "crates/agent/src/agent_loop.rs"
  - "crates/agent/src/model/router.rs"
  - "crates/agent/src/telemetry.rs"
  - "crates/agent/src/test/agent_loop/test_telemetry.rs"
severity: user-facing
source: backfilled
---

# fix(agent): record provider time to first chunk on agent-session turns

[#7704](https://github.com/macro-inc/macro/pull/7704), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **Timing bypasses the flag.** `record_request` always parks the `chat` span and stamps the request time; only the GenAI enrichment (tool definitions, messages, request params, finish reasons, output) stays behind `enabled`. With telemetry off, each `chat_streaming` span now gets `macro.genai.chat.time_to_first_chunk_ms` / `macro.genai.chat.first_chunk_kind` and nothing else from us. Disabled paths release the parked span instead of leaving it open.
- **The run span carries it.** The first model call's value goes on the run span (`agent.turn` with telemetry off, `invoke_agent` with it on) as `agent.stream.first_chunk_ms` / `agent.stream.first_chunk_kind`. `agent.turn` also gets `agent.model` (`invoke_agent` already has `gen_ai.request.model`). The slot lives in `GenAiContext`, because a call whose first output arrives whole is recorded by rig's turn hook, not the stream driver.
- **Replaces `agent.stream.first_item_ms`.** That field measured driver start to the first rig item, which includes rig's own pre-request work. It's removed so there's one definition: request to first chunk, the same number as on the call's `chat` span.

`agent.acp.prompt` (session-actor side) is untouched. Getting the value there means carrying it across ACP, and `agent.turn` already sits on the same trace with no join through `chat_streaming`.

## How it was found

_not recorded_

## Prevention

- `cargo test -p agent` (194 pass), including the new `a_loop_with_telemetry_off_still_records_each_first_chunk` (with telemetry off: both `chat` spans carry TTFC and kind, no finish reasons, and `agent.turn` carries the first call's value) and an updated `the_run_span_records_how_the_provider_stream_behaved`.
- `just check`, `cargo fmt --all -- --check`. `cargo clippy -p agent --all-targets`: no new warnings.

## Prior art

_not recorded_
