---
pr: 10141
title: "fix(calls): accept bodyless meeting joins"
date: 2026-11-09
area: "calls"
crates:
  - "call"
paths:
  - "crates/call/AGENTS.md"
  - "crates/call/src/inbound/axum_router/meetings.rs"
  - "crates/call/src/inbound/axum_router/test.rs"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: backfilled
---

# fix(calls): accept bodyless meeting joins

[#10141](https://github.com/macro-inc/macro/pull/10141), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

Signed-in joins through instant and scheduled call links return HTTP 400 because the app sends an empty POST with `Content-Type: application/json`. The optional JSON extractor rejects that request before the handler or its feature-flag check runs.

## Fix

- Treat an empty meeting-join body as the existing app request, preserving switch/reconnect behavior regardless of the programmatic-calls flag.
- Keep JSON validation and configured body limits for nonempty SDK requests.
- Cover the browser's headers, both flag states and credential types, SDK settings, malformed bodies, and size limits; document the compatibility contract.

The fix ships in `document_storage_service` through the `cloud-storage-service` deployment. It requires no frontend release or database migration.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
