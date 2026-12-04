---
pr: 9119
title: "fix(tasks): keep title-row property chips mounted across refetches"
date: 2026-10-29
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.tsx"
  - "apps/web/src/features/property/extractors/PropertyText.test.tsx"
  - "apps/web/src/features/property/extractors/PropertyText.tsx"
  - "apps/web/src/features/property/extractors/PropertyUserStack.test.tsx"
  - "apps/web/src/features/property/extractors/PropertyUserStack.tsx"
  - "apps/web/src/features/property/hooks/usePropertyEntityDisplay.test.tsx"
  - "apps/web/src/features/property/hooks/usePropertyEntityDisplay.tsx"
severity: user-facing
source: backfilled
---

# fix(tasks): keep title-row property chips mounted across refetches

[#9119](https://github.com/macro-inc/macro/pull/9119), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Every emission of a task's properties (the optimistic write, then the refetch) carries new `Property` objects, and the task title row keyed its chips by object identity, so one priority change rebuilt every chip twice: the project chip showed "Loading..." each time while a fresh `InitiativeIdentity` read waited on the cache worker (three requests per change), and the assignee chip re-resolved its user. The chips are now keyed by `propertyId` and the single-entity text and avatar stack by `entity_id`, so they update in place. `usePropertyEntityDisplay` also memoizes the entity id and type it is given, because its callers derive them from the property value: without that, an equal project id still rebuilt the project query (and its feature-flag read) on every emission.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx`
- `apps/web/src/features/property/extractors/PropertyText.test.tsx`
- `apps/web/src/features/property/extractors/PropertyUserStack.test.tsx`
- `apps/web/src/features/property/hooks/usePropertyEntityDisplay.test.tsx`

## Prior art

_not recorded_
