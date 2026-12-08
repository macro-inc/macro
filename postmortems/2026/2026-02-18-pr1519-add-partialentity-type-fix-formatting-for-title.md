---
pr: 1519
title: "fix(entity): add PartialEntity type, fix formatting for title extractor"
date: 2026-02-18
area: "entity"
crates: []
paths:
  - "js/app/packages/entity/src/extractors/entity-title.tsx"
  - "js/app/packages/entity/src/types/entity.ts"
severity: user-facing
source: enriched
---

# fix(entity): add PartialEntity type, fix formatting for title extractor

[#1519](https://github.com/macro-inc/macro/pull/1519), merged 2026-02-18.

## Symptom

Document titles were formatted without regard to file type.

## Root cause

The document branch in `entity-title.tsx` called `formatDocumentName` with the name alone for every document.

## Fix

The extractor passes `fileType` for ordinary documents and keeps name-only formatting for tasks and Markdown files. `entity.ts` adds `PartialEntity` for cases where only selected fields are required.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
