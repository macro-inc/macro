---
pr: 1444
title: "fix(agents): run Gemini 4 Neon and Carbon again and list them as release channels"
date: 2026-12-14
area: "agents"
crates:
  - "macro_entrypoint"
  - "agent_loop"
  - "agent_harness_service"
  - "web"
  - "docs"
paths:
  - "apps/web/src/lib/core/component/AI/constant/model-channels.test.ts"
  - "apps/web/src/lib/core/component/AI/constant/model-channels.ts"
  - "crates/ai/primitives/agent_loop/src/model/channels.rs"
  - "crates/ai/primitives/agent_loop/src/model/channels/test.rs"
  - "crates/ai/primitives/agent_loop/src/test/agent_loop/mod.rs"
  - "crates/ai/primitives/agent_loop/src/test/agent_loop/test_live_gemini_4.rs"
  - "crates/platform/macro_entrypoint/AGENTS.md"
  - "crates/platform/macro_entrypoint/src/lib.rs"
  - "crates/platform/macro_entrypoint/src/test.rs"
  - "docs/agent-guide/ai-chat.md"
  - "services/agent_harness_service/src/main.rs"
  - "postmortems/2026/2026-12-14-pr1444-run-gemini-4-neon-and-carbon-again-and-list-them-as-release-channels.md"
severity: user-facing
source: written
---

# fix(agents): run Gemini 4 Neon and Carbon again and list them as release channels

[#1444](https://github.com/macro-inc/macro-internal/pull/1444).

## Symptom

On dev, every agent turn and subagent on Gemini 4 Neon or Carbon failed with
"Gemini 4 requires provider request tracing to be disabled". Production never
listed either model.

## Root cause

#20 added `macro_entrypoint`'s dependency log filter as a layer of its own. A
layer without a filter enables every callsite it doesn't refuse, so
`tracing::event_enabled!(target: "rig::streaming", TRACE)` held at
`RUST_LOG=info`, and `GeminiCompletionModel::stream` refused every Gemini 4
stream to keep rig's request dump (with private thought signatures) out of the
logs. Production runs a release from before #20 but has no
`GOOGLE_GEMINI_FRONTIER_API_KEY`, the catalog's only switch since #207.

## Fix

The dependency filter is combined into each sink's own filter, so nothing a
sink drops is enabled. The harness also quiets rig's debug and trace, so its
payload dumps never reach a sink and the guard holds at any `RUST_LOG`. Neon
and Carbon became release channels. The prd key is an additional action.

## How it was found

Code reading from the guard's message, then the harness's production
subscriber rebuilt in a test (enabled: true) and a live Neon call through
`AgentLoop` that failed before the fix and passed after it.

## Prevention

`the_dependency_filter_enables_nothing_the_sinks_drop` asserts a trace event
no sink takes stays disabled; the `macro_entrypoint` guide says never to add a
filter as a layer of its own. `live_gemini_4_streams_tool_calls_and_replays_signatures`
(ignored, dev keys) drives the Gemini 4 path end to end.

## Prior art

- [#207](https://github.com/macro-inc/macro-internal/pull/207) made the
  dedicated key the catalog's switch and noted production has no key.
- [#20](https://github.com/macro-inc/macro-internal/pull/20) introduced the
  plain-layer dependency filter.
