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
source: backfilled
---

# fix: cors due to otel broke history

[#5350](https://github.com/macro-inc/macro/pull/5350), merged 2026-07-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `services/sync-service/tests/cors.test.ts`

## Prior art

_not recorded_
