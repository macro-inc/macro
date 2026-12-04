---
pr: 7175
title: "fix(preview): queue Vite module fan-out instead of refusing as text/plain"
date: 2026-09-29
area: "preview"
crates:
  - "agent_preview"
  - "preview_gateway"
paths:
  - "crates/agent_preview/src/domain/service.rs"
  - "crates/agent_preview/src/inbound/http.rs"
  - "services/preview_gateway/README.md"
severity: user-facing
source: enriched
---

# fix(preview): queue Vite module fan-out instead of refusing as text/plain

[#7175](https://github.com/macro-inc/macro/pull/7175), merged 2026-09-29.

## Symptom

A cold Vite preview could fail to load JavaScript modules with MIME-type errors.

## Root cause

The preview gateway used `try_acquire` on a 512-slot semaphore, so simultaneous module requests received plain-text refusal bodies.

## Fix

The HTTP and WebSocket handlers wait for a permit and cancel the wait with the lease. `PreviewService` raises the HTTP limit to 4096 and removes the temporary authorization slot.

## How it was found

The PR body records browser module-load errors on a cold Vite preview.

## Prevention

No new regression test added.

## Prior art

None found.
