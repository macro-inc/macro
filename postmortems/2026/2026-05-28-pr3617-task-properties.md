---
pr: 3617
title: "fix(ai): task properties"
date: 2026-05-28
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/ai_tools/Cargo.toml"
  - "rust/cloud-storage/ai_tools/src/build_context.rs"
  - "rust/cloud-storage/ai_tools/src/lib.rs"
  - "rust/cloud-storage/ai_tools/src/tool_context.rs"
  - "rust/cloud-storage/document_cognition_service/src/api/context/test.rs"
  - "rust/cloud-storage/document_cognition_service/src/main.rs"
  - "rust/cloud-storage/mcp_service/src/context.rs"
  - "rust/cloud-storage/memory/src/context.rs"
severity: user-facing
source: enriched
---

# fix(ai): task properties

[#3617](https://github.com/macro-inc/macro/pull/3617), merged 2026-05-28.

## Symptom

AI task operations could run without the real task properties service.

## Root cause

The tool context set `task_properties_service` to `NoOpTaskProperties`, even though it had access to a database-backed properties service.

## Fix

Build the shared properties service and task adapter in `ai_tools/src/build_context.rs` before assembling the task tool context. Wire the adapter in place of the no-op and reuse the properties service for the properties tools.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
