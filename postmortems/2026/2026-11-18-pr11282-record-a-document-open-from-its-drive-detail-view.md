---
pr: 11282
title: "fix(drive): record a document open from its Drive detail view"
date: 2026-11-18
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/components/FileDetail.test.tsx"
  - "apps/web/src/features/drive-view/components/FileDetail.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.test.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.tsx"
  - "apps/web/src/lib/core/internal/track-open.test.ts"
  - "apps/web/src/lib/core/internal/track-open.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(drive): record a document open from its Drive detail view

[#11282](https://github.com/macro-inc/macro/pull/11282), merged 2026-11-18.

## Symptom

Opening a document in a Drive detail view did not update history or move it up in Recents and Quick Access.

## Root cause

`FileDetailLoadGate` emitted analytics without calling the history and local-view tracking in `BlockLoader`.

## Fix

Extract `trackOpen` in `core/internal/track-open.ts` and call it from both loaders. Record the authenticated open once when detail data is ready.

## How it was found

_not recorded_

## Prevention

`FileDetail.test.tsx`, `BlockLoader.test.tsx`, and `track-open.test.ts` cover recording opens and avoiding duplicates.

## Prior art

None found.
