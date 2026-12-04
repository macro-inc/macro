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
source: backfilled
---

# fix(search): hide redundant show-more for singleton hits

[#2892](https://github.com/macro-inc/macro/pull/2892), merged 2026-04-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Hide the search "show more" expander when the snippet already renders the full hit content. For singleton hits on email/call entities, compare `windowSearchMatch(content, chars)` to the original — if nothing was trimmed, drop the section. Calls now use the same `HighlightRender + windowSearchMatch` rendering as emails.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
