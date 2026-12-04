---
pr: 1310
title: "fix: ensure fresh search gets timestamps"
date: 2026-02-04
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/PropertyFilter/FilterValueEntity.tsx"
  - "js/app/packages/app/component/command/Konsole.tsx"
  - "js/app/packages/app/component/property-edit-modal/hooks/useEntitiesForProperty.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu.tsx"
  - "js/app/packages/core/component/Properties/component/modal/shared/PropertyEntitySelector.tsx"
  - "js/app/packages/core/component/Properties/component/modal/shared/entityUtils.ts"
  - "js/app/packages/core/component/RecipientSelector.tsx"
  - "js/app/packages/core/user/dmActivity.ts"
  - "js/app/packages/core/user/index.ts"
  - "js/app/packages/core/user/types.ts"
  - "js/app/packages/core/util/freshSort.test.ts"
  - "js/app/packages/core/util/freshSort.ts"
severity: user-facing
source: backfilled
---

# fix: ensure fresh search gets timestamps

[#1310](https://github.com/macro-inc/macro/pull/1310), merged 2026-02-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

timestamps were wrapped in data fields and while the old code let us avoid duplicating a bunch of mapper types, it came at the cost of no type safety so we didn't get the timestamp data for sorting anyways. i made a design decision to be explicit about passing in mappers to fresh search to prevent any failed type checks. there's definitely a more elegant solution here, and i think it's mostly a problem of different entities/combined items/recipient items all defining similar types with similar helpers without sharing code between them. that's a separate beast to tackle though.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/core/util/freshSort.test.ts`

## Prior art

_not recorded_
