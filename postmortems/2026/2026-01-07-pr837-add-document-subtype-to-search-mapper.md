---
pr: 837
title: "fix: add document subtype to search mapper"
date: 2026-01-07
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/queries/search.ts"
severity: user-facing
source: enriched
---

# fix: add document subtype to search mapper

[#837](https://github.com/macro-inc/macro/pull/837), merged 2026-01-07.

## Symptom

Mapped document search results omitted the document subtype.

## Root cause

In `macro-entity/src/queries/search.ts`, `useMapSearchResponseItem` did not copy `result.sub_type` into the document model.

## Fix

Map `sub_type` to the document's `subType` property. Convert a missing or null subtype to `undefined`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
