---
pr: 2414
title: "fix: command k safe name"
date: 2026-04-07
area: "repo"
crates: []
paths:
  - "js/app/packages/core/context/quickAccess/QuickAccessProvider.tsx"
  - "js/app/packages/queries/soup/transform-utils.ts"
severity: user-facing
source: enriched
---

# fix: command k safe name

[#2414](https://github.com/macro-inc/macro/pull/2414), merged 2026-04-07.

## Symptom

Untitled notes and tasks appeared with blank names in Command K and mentions.

## Root cause

`historyItemToEntity` sent the raw history name to `formatDocumentName` without supplying a fallback for an empty name.

## Fix

Pass the history item's type, file type, and subtype to `itemToSafeName` before formatting it in `QuickAccessProvider.tsx`. The helper supplies the default name for an untitled item.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
