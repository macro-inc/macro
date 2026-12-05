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
source: enriched
---

# fix: ensure fresh search gets timestamps

[#1310](https://github.com/macro-inc/macro/pull/1310), merged 2026-02-04.

## Symptom

Fresh search ranking did not use the recency timestamps carried by some entity types.

## Root cause

The shared `createFreshSearch` mapping lacked type information for timestamps wrapped in entity data fields.

## Fix

Pass explicit timestamp mappers into `createFreshSearch` from the command, mention, recipient, and property pickers. Reuse shared entity timestamp and direct-message activity helpers where applicable.

## How it was found

_not recorded_

## Prevention

Update the ranking tests in `core/util/freshSort.test.ts` alongside the mapper changes.

## Prior art

None found.
