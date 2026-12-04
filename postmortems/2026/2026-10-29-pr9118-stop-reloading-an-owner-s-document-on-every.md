---
pr: 9118
title: "fix(documents): stop reloading an owner's document on every access poll"
date: 2026-10-29
area: "documents"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/access-requests/core/types.ts"
  - "apps/web/src/features/drive-view/components/FileDetail.test.tsx"
  - "apps/web/src/features/drive-view/components/FileDetail.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.test.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.tsx"
severity: user-facing
source: backfilled
---

# fix(documents): stop reloading an owner's document on every access poll

[#9118](https://github.com/macro-inc/macro/pull/9118), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The access-requests poll can report an owner as `edit` while the loaded document reports `owner`, so `FileDetailLoadGate` and `BlockLoader` saw a permission change on every 30-second poll and tore down the document, its queries, and its collaboration session. Both hosts now compare through `matchesConfirmedAccess`, where a loaded owner matches a confirmed edit; any other difference still reloads as before. `useSharedAccessUpdates` still reports unchanged confirmations because `BlockLoader` relies on them to correct a load that raced an access change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/drive-view/components/FileDetail.test.tsx`
- `apps/web/src/lib/core/internal/BlockLoader.test.tsx`

## Prior art

_not recorded_
