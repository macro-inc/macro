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
source: backfilled
---

# fix: shared documents get added to history on open

[#1306](https://github.com/macro-inc/macro/pull/1306), merged 2026-02-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

cleans up a bunch of code related to upsert to user history. notice this only applies to cloud storage item type which is what the history endpoint handles (document/chat/project), so emails needs to be handled separately

there's some further work that needs to be done. viewed at being used but not actually existing from the history server response is one problem, since we can't rely on command k and mentions menu to have the correct sort order. another one is that fresh search doesn't actually work for mentions because the items we were passing in don't have any time stamps top-level, this is a type error that i will follow up on.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/queries/history/tests/history.test.tsx`

## Prior art

_not recorded_
