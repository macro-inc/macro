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
source: backfilled
---

# fix(ai): coerce non-object tool_use input and stop logging previous_memory

[#5565](https://github.com/macro-inc/macro/pull/5565), merged 2026-08-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Anthropic rejects a `tool_use.input` that isn't a JSON object, which a malformed/empty tool-call-args string could produce as `null`; this coerces it to `{}` at the source (`crates/agent::hook`) and as a replay backstop (`crates/agent::convert`), and stops the `generate_memory` tracing span from capturing the user's full `previous_memory` content.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/agent/src/test/test_convert.rs`
- `crates/agent/src/test/test_hook.rs`

## Prior art

_not recorded_
