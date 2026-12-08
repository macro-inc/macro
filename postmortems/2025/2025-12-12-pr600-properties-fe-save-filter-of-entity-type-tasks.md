---
pr: 600
title: "fix [properties-fe] - save / filter of entity type tasks"
date: 2025-12-12
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/input/ToolsetSelector.tsx"
  - "js/app/packages/core/component/Properties/component/modal/shared/PropertyEntitySelector.tsx"
severity: user-facing
source: enriched
---

# fix [properties-fe] - save / filter of entity type tasks

[#600](https://github.com/macro-inc/macro/pull/600), merged 2025-12-12.

## Symptom

Task references could be saved as documents, and tasks appeared among document choices in the property entity selector.

## Root cause

`getEntityType` and the history filter used the top-level item type, which is `document` for tasks.

## Fix

`PropertyEntitySelector.tsx` maps documents with subtype `task` to `TASK` when deriving the saved entity type. The generic item history filter excludes task documents.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
