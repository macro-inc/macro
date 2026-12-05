---
pr: 8408
title: "fix(sync-service): export durable object fetch errors with their request"
date: 2026-10-22
area: "sync-service"
crates:
  - "sync-service"
paths:
  - "services/sync-service/src/durable_object.rs"
severity: user-facing
source: enriched
---

# fix(sync-service): export durable object fetch errors with their request

[#8408](https://github.com/macro-inc/macro/pull/8408), merged 2026-10-22.

## Symptom

MCP spreadsheet reads returned a generic 502, and the underlying Durable Object failure was difficult to diagnose from its trace.

## Root cause

`durable_object.rs` attached fetch error context after the request telemetry scope had ended, so the error could miss that trace's export.

## Fix

The fetch error is contextualized and logged inside the span and its telemetry scope. This exports the underlying error with the request.

## How it was found

Retained traces identified a sync-service 500 on the document state request while the editing worker returned 502.

## Prevention

No new regression test added.

## Prior art

None found.
