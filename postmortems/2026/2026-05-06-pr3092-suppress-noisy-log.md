---
pr: 3092
title: "fix(ai): suppress noisy log"
date: 2026-05-06
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/chat/src/outbound/postgres/mod.rs"
severity: user-facing
source: enriched
---

# fix(ai): suppress noisy log

[#3092](https://github.com/macro-inc/macro/pull/3092), merged 2026-05-06.

## Symptom

Resolved-message lookups emitted noisy error logs.

## Root cause

Both `get_resolved_message` implementations in `chat/src/outbound/postgres/mod.rs` enabled automatic error output on the tracing span.

## Fix

Remove `err` from the tracing attributes in the `ChatRepo` and `MessageRepo` implementations. Retain the spans and their existing arguments.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
