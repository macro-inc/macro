---
pr: 4606
title: "fix(agent): auto-load searched tools and self-heal unloaded tool calls"
date: 2026-07-08
area: "agent"
crates: []
paths:
  - "js/app/packages/service-clients/service-cognition/generated/tools/schemas.ts"
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "rust/cloud-storage/agent/src/hook.rs"
  - "rust/cloud-storage/agent/src/model/router.rs"
  - "rust/cloud-storage/agent/src/test/agent_loop/mod.rs"
  - "rust/cloud-storage/agent/src/test/agent_loop/test_tool_search.rs"
  - "rust/cloud-storage/agent/src/test/test_hook.rs"
  - "rust/cloud-storage/ai_tools/src/search_tools.rs"
  - "rust/cloud-storage/ai_tools/src/search_tools/test.rs"
  - "rust/cloud-storage/prompt/src/connected_toolsets.rs"
severity: user-facing
source: backfilled
---

# fix(agent): auto-load searched tools and self-heal unloaded tool calls

[#4606](https://github.com/macro-inc/macro/pull/4606), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes the silent empty-turn stall on integration tool calls: models nondeterministically skipped the `LoadTools` step of the search → load → call protocol, so the announced tool was never advertised and the turn ended with no dispatched call and no error.

- `SearchTools` now auto-loads its top 8 matches (capped so broad queries can't permanently bloat subsequent requests); the remainder is returned as `additional_matches` for explicit `LoadTools`.
- `StreamBridge` recovers invalid tool calls instead of failing the stream: unloaded-but-searchable names are loaded and retried; unknown names get corrective feedback (retry budget: 2).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/agent/src/test/agent_loop/test_tool_search.rs`
- `rust/cloud-storage/agent/src/test/test_hook.rs`

## Prior art

_not recorded_
