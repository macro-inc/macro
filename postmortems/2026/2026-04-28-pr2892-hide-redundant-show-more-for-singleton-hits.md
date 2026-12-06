---
pr: 2892
title: "fix(search): hide redundant show-more for singleton hits"
date: 2026-04-28
area: "search"
crates: []
paths:
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
  - "js/app/packages/entity/src/composed/list-entity/automation.tsx"
  - "js/app/packages/entity/src/composed/list-entity/call.tsx"
  - "js/app/packages/entity/src/composed/list-entity/channel.tsx"
  - "js/app/packages/entity/src/composed/list-entity/email.tsx"
  - "js/app/packages/entity/src/composed/list-entity/narrow-inbox-layout.tsx"
  - "js/app/packages/entity/src/composed/list-entity/narrow-layout.tsx"
  - "js/app/packages/entity/src/composed/list-entity/shared.tsx"
  - "js/app/packages/entity/src/composed/list-entity/task.tsx"
  - "js/app/packages/entity/src/composed/list-entity/wide-layout.tsx"
  - "js/app/packages/entity/src/extractors-search/HitSnippet.tsx"
  - "js/app/packages/entity/src/extractors-search/snippet-entity.ts"
  - "js/app/packages/macro-entity/src/queries/rename.ts"
severity: user-facing
source: enriched
---

# fix(search): hide redundant show-more for singleton hits

[#2892](https://github.com/macro-inc/macro/pull/2892), merged 2026-04-28.

## Symptom

Email and call search rows could show a Show more control when their only hit already fit in the snippet.

## Root cause

The row renderer showed a hit section without checking whether the singleton snippet had discarded any text.

## Fix

The entity row code compares `windowSearchMatch` output with the original hit and suppresses the expander when they match. Call rows use the same `HighlightRender` and snippet windowing as email rows.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
