---
pr: 7646
title: "fix(agent): keep the Anthropic prompt cache across LoadTools and sessions"
date: 2026-10-06
area: "agent"
crates:
  - "agent"
  - "agent_inmem"
  - "ai_projections"
  - "src"
paths:
  - "crates/agent/src/agent_loop.rs"
  - "crates/agent/src/hook.rs"
  - "crates/agent/src/lib.rs"
  - "crates/agent/src/model/anthropic.rs"
  - "crates/agent/src/model/anthropic/test.rs"
  - "crates/agent/src/model/anthropic_prompt_layout.rs"
  - "crates/agent/src/model/anthropic_prompt_layout/test.rs"
  - "crates/agent/src/model/metering_http/test.rs"
  - "crates/agent/src/model/mod.rs"
  - "crates/agent/src/model/router.rs"
  - "crates/agent/src/test/agent_loop/mod.rs"
  - "crates/agent/src/test/agent_loop/test_prompt_cache.rs"
  - "crates/agent/src/test/test_hook.rs"
  - "crates/agent/src/test/test_router.rs"
  - "crates/agent/src/tool_adapter.rs"
  - "crates/agent_inmem/src/outbound/rig_engine/measure_prompt_cache.rs"
  - "crates/agent_inmem/src/outbound/rig_engine/test.rs"
  - "crates/agent_inmem/src/rig_engine.rs"
  - "crates/ai_projections/src/outbound/agent_generator.rs"
severity: user-facing
source: backfilled
---

# fix(agent): keep the Anthropic prompt cache across LoadTools and sessions

[#7646](https://github.com/macro-inc/macro/pull/7646), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **A (Anthropic, probed models only).** Catalog tools are declared upfront with `defer_loading: true`, so `tools` never changes during a run. LoadTools, SearchTools, and the hook's auto-load of a deferred tool called before loading now put `tool_reference` blocks in the loading call's result. The tool's own text moves into a `<tool_result_text>` block right after that message's tool results: the API returns 400 if a result mixes `tool_reference` with anything else.
  - **Models:** a tool search probe against the real API on 2026-10-06 passed on opus-4-7, opus-4-8, opus-5, opus-5-5, sonnet-4-6, sonnet-5, sonnet-5-5 and haiku-4-5. Each read the full prefix back after the load and called the tool with correct arguments; none needed a beta header. Fable 5/5.1 aren't reachable for our org, so they stay off the list. Models not on the list, and every non-Anthropic provider, keep the old register-the-tool path.
  - **Why not native server-side tool search:** rig 0.41 can't parse `tool_search_tool_result` blocks, and its tool results only carry text and images.
- **B.** `system_prompt` now returns `SystemPrompt::split(shared, rest)`, split right after the static Macro prompt. The order is unchanged (identity first, memory last), and joined it is byte-identical to before. Anthropic sends the two parts as separate system blocks, each with its own breakpoint. That makes 4 breakpoints: last eager tool, shared system, per-session system, automatic tail. Other providers get the joined string, as before.
- **Mechanism.** Rig can't express a breakpoint on the first system block or a `tool_reference`. So the planner (`LaidOutModel`) declares a `PromptLayout` in the body, and `model/anthropic_prompt_layout.rs` (`AnthropicPromptLayout`, wrapping the metering adapter) applies and strips it.
  - The adapter is strict: if the body doesn't have the shape the layout declares, the request fails.
  - A body without a layout is forwarded byte for byte.
  - The metering adapter sees the final body and still parses usage, cache read/write included (tested).

## How it was found

_not recorded_

## Prevention

- **`agent`:** layout unit tests, one per rule and per strict failure. Routed end-to-end tests over a scripted transport check that:
  - bodies are byte-stable across a LoadTools step;
  - two sessions share the first system block;
  - a deferred tool called before loading gets its reference;
  - a model without tool references still loads by registering;
  - OpenAI receives identical bytes with or without the split.
- **Other tests:** a capability-list test, and a metering test on a reshaped request.
- **`agent_inmem`:** `system_prompt` split test.
- **Runs:** `cargo test -p agent -p agent_inmem` passed (193 + 107) against a per-worktree DB. The only changes after that run are rustfmt, `&*` on one `ai_projections` caller, and the ignored measurement test. A re-run was blocked because the shared Postgres on :5432 disappeared and my stack couldn't start. Workspace clippy (`-D warnings`), `just check`, `cargo fmt --check`, `cargo x deps --check` and `cargo x kafka-topics --check` all pass.

## Prior art

_not recorded_
