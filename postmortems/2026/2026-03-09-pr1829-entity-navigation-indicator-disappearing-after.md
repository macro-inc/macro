---
pr: 1829
title: "fix: entity navigation indicator disappearing after navigation"
date: 2026-03-09
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/EntityNavigationIndicator.tsx"
  - "js/app/packages/app/component/next-soup/utils.ts"
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
severity: user-facing
source: enriched
---

# fix: entity navigation indicator disappearing after navigation

[#1829](https://github.com/macro-inc/macro/pull/1829), merged 2026-03-09.

## Symptom

The entity navigation indicator could disappear after opening an item from the unified list.

## Root cause

`openEntityInSplitFromUnifiedList` derived `referredFrom` from the active split's content ID and could leave it undefined. The indicator required a list-view ID.

## Fix

Always mark list-opened entities with the `list-view` referral in `next-soup/utils.ts`. Update `layoutManager.ts` and `EntityNavigationIndicator.tsx` to use that stable value.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1416](https://github.com/macro-inc/macro/pull/1416): Changed split opening for unified-list entities.
