---
pr: 5565
title: "fix(ai): coerce non-object tool_use input and stop logging previous_memory"
date: 2026-08-11
area: "ai"
crates:
  - "agent"
  - "memory"
paths:
  - "crates/agent/src/convert.rs"
  - "crates/agent/src/hook.rs"
  - "crates/agent/src/test/test_convert.rs"
  - "crates/agent/src/test/test_hook.rs"
  - "crates/memory/src/domain/service.rs"
severity: user-facing
source: enriched
---

# fix(ai): coerce non-object tool_use input and stop logging previous_memory

[#5565](https://github.com/macro-inc/macro/pull/5565), merged 2026-08-11.

## Symptom

The model provider rejected tool calls whose input was not a JSON object. A memory-generation trace could also contain the user's full prior memory.

## Root cause

The agent hook could parse bad or empty tool arguments into a non-object, and `convert_assistant` replayed stored inputs as-is. The memory service included `previous_memory` in span fields.

## Fix

Coerce non-object tool arguments to an empty object in `crates/agent/src/hook.rs` and again when replaying messages in `convert.rs`. Exclude `previous_memory` from the memory-generation span.

## How it was found

_not recorded_

## Prevention

Add argument normalization coverage for live and replayed tool calls in `crates/agent/src/test/test_hook.rs` and `test_convert.rs`.

## Prior art

None found.
