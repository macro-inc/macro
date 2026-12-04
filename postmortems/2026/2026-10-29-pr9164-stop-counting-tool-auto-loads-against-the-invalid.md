---
pr: 9164
title: "fix(agent): stop counting tool auto-loads against the invalid-call budget"
date: 2026-10-29
area: "agent"
crates:
  - "agent"
paths:
  - "crates/agent/src/hook.rs"
  - "crates/agent/src/model/router.rs"
  - "crates/agent/src/test/agent_loop/test_tool_search.rs"
severity: user-facing
source: enriched
---

# fix(agent): stop counting tool auto-loads against the invalid-call budget

[#9164](https://github.com/macro-inc/macro/pull/9164), merged 2026-10-29.

## Symptom

A turn could fail with `UnknownToolCall` after calling a third valid deferred tool.

## Root cause

The agent framework counted successful deferred tool auto-loads and unknown names against the same two-retry budget.

## Fix

Move the unknown-tool budget into `StreamBridge` in `crates/agent/src/hook.rs`. Charge only names absent from the searchable catalog and let turn depth bound successful auto-load retries.

## How it was found

The PR body records production counts for successful auto-loads and turns lost to the shared budget.

## Prevention

`test_tool_search.rs` covers three valid deferred loads in one turn and repeated unknown tool names.

## Prior art

None found.
