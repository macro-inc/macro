---
pr: 899
title: "fix [properties-fe] - document subtype type fixes"
date: 2026-01-09
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/command/KonsoleItem.tsx"
  - "js/app/packages/core/component/ItemPreview.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/utils/mentionsUtils.ts"
  - "js/app/packages/core/component/Properties/component/modal/shared/PropertyEntitySelector.tsx"
  - "js/app/packages/core/constant/allBlocks.ts"
  - "js/app/packages/core/signal/preview.ts"
  - "js/app/packages/core/util/getItemBlockName.ts"
  - "js/app/packages/macro-entity/src/queries/dss.ts"
severity: user-facing
source: enriched
---

# fix [properties-fe] - document subtype type fixes

[#899](https://github.com/macro-inc/macro/pull/899), merged 2026-01-09.

## Symptom

The frontend type check flagged document subtype handling.

## Root cause

The command item preview used `BasicDocumentSubType` for data represented by the generated `BasicDocumentSubTypeProperty` type.

## Fix

Use the generated property type and narrow absent subtypes explicitly in `js/app/packages/app/component/command/KonsoleItem.tsx`. Adjust subtype handling in `ItemPreview.tsx` and `mentionsUtils.ts` and use the file type when a subtype is absent.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
