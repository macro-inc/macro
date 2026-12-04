---
pr: 6382
title: "fix(web): do not post document history for GitHub PR entities"
date: 2026-09-14
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/internal/trackBlockOpened.test.ts"
  - "apps/web/src/lib/core/internal/trackBlockOpened.ts"
  - "apps/web/src/lib/service-clients/service-storage/itemType.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/itemType.ts"
severity: user-facing
source: backfilled
---

# fix(web): do not post document history for GitHub PR entities

[#6382](https://github.com/macro-inc/macro/pull/6382), merged 2026-09-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Opening a PR block was mapped to item type `document`, so the client POSTed /history/document/{foreign_entity_id} and got 401 from document ACL. Map `pr` to `foreign` so open-tracking skips that call.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/internal/trackBlockOpened.test.ts`
- `apps/web/src/lib/service-clients/service-storage/itemType.test.ts`

## Prior art

_not recorded_
