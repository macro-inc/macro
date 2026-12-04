---
pr: 4643
title: "fix(tags): type-specific entity icons in ListEntities tool results"
date: 2026-07-08
area: "tags"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/tool/ListEntities.tsx"
severity: user-facing
source: enriched
---

# fix(tags): type-specific entity icons in ListEntities tool results

[#4643](https://github.com/macro-inc/macro/pull/4643), merged 2026-07-08.

## Symptom

Document results in the ListEntities tool all showed a generic Markdown icon.

## Root cause

In `tool/ListEntities.tsx`, `ListEntitiesToolResponse` returned `WideFileMd` for document rows without looking at the document type.

## Fix

Render `EntityIcon` with the block name derived from the item subtype or file type. This selects the relevant icon for tasks, PDFs, canvases, and other document types.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
