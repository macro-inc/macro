---
pr: 1306
title: "fix: shared documents get added to history on open"
date: 2026-02-03
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/definition.ts"
  - "js/app/packages/block-chat/definition.ts"
  - "js/app/packages/core/internal/BlockLoader.tsx"
  - "js/app/packages/core/internal/trackAndReload.tsx"
  - "js/app/packages/core/internal/trackBlockOpened.ts"
  - "js/app/packages/core/util/freshSort.ts"
  - "js/app/packages/queries/history/history.ts"
  - "js/app/packages/queries/history/tests/history.test.tsx"
  - "js/app/packages/queries/history/transforms.ts"
  - "js/app/packages/service-clients/service-storage/client.ts"
  - "js/app/packages/service-clients/service-storage/service.ts"
severity: user-facing
source: enriched
---

# fix: shared documents get added to history on open

[#1306](https://github.com/macro-inc/macro/pull/1306), merged 2026-02-03.

## Symptom

Opening a shared document did not add it to the user's history.

## Root cause

Open tracking was split between `BlockLoader.tsx` and individual block definitions. The optimistic history update only updated the viewed timestamp on an existing entry.

## Fix

Call the new `track` helper in `trackBlockOpened.ts` from `BlockLoader.tsx` to upsert opens for cloud storage item types. Update the history cache through the shared mutation and move the viewed item to the front. Remove the old document and chat tracking paths.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
