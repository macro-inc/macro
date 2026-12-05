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
source: enriched
---

# fix(agent): auto-load searched tools and self-heal unloaded tool calls

[#4606](https://github.com/macro-inc/macro/pull/4606), merged 2026-07-08.

## Symptom

An integration tool turn could end silently with no dispatched call.

## Root cause

Models sometimes skipped `LoadTools` between discovery and invocation, leaving the announced tool unavailable when called.

## Fix

Have `SearchTools` load its top eight matches and return the rest for explicit loading. In `agent/src/hook.rs`, let `StreamBridge` recover an unloaded searchable call or give corrective feedback for an unknown name, with a two-retry budget.

## How it was found

_not recorded_

## Prevention

Add tool-search staging tests in `ai_tools/src/search_tools/test.rs` and agent loop and hook coverage in `agent/src/test/`.

## Prior art

None found.
