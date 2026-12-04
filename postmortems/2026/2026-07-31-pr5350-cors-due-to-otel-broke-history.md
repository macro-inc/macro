---
pr: 5350
title: "fix: cors due to otel broke history"
date: 2026-07-31
area: "repo"
crates:
  - "sync-service"
  - "web"
paths:
  - "apps/web/src/features/block-md/component/sidepanel/MarkdownSidePanelSections.tsx"
  - "apps/web/src/features/block-md/history/HistoryContext.tsx"
  - "apps/web/src/lib/service-clients/service-sync/client.ts"
  - "services/sync-service/src/durable_object.rs"
  - "services/sync-service/tests/cors.test.ts"
severity: user-facing
source: enriched
---

# fix: cors due to otel broke history

[#5350](https://github.com/macro-inc/macro/pull/5350), merged 2026-07-31.

## Symptom

Markdown history could fail to load and still display “No history yet.”

## Root cause

The sync service CORS headers omitted the trace context headers the web client sent, and the history panel used the empty fallback for request failures.

## Fix

`durable_object.rs` allows the tracing headers. `HistoryContext.tsx` retains query errors and `MarkdownSidePanelSections.tsx` shows a load error when appropriate.

## How it was found

_not recorded_

## Prevention

`services/sync-service/tests/cors.test.ts` asserts that the preflight allows W3C trace context headers.

## Prior art

- [#4877](https://github.com/macro-inc/macro/pull/4877): addressed an earlier failure to load document history.
