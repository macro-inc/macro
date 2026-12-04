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
source: enriched
---

# fix(tasks): keep title-row property chips mounted across refetches

[#9119](https://github.com/macro-inc/macro/pull/9119), merged 2026-10-29.

## Symptom

Changing task priority could remount unrelated title chips, flashing Loading on the project and re-resolving assignees.

## Root cause

`InlineTaskProperties` keyed by object identity, and optimistic and fetched updates each recreated the property objects. Equal entity identifiers could also rebuild the underlying query.

## Fix

`InlineTaskProperties.tsx` keys chips by property ID, and `PropertyText.tsx` and `PropertyUserStack.tsx` use entity IDs. `usePropertyEntityDisplay.tsx` memoizes the entity ID and type inputs.

## How it was found

The PR body records repeated project cache requests and loading states during a priority change.

## Prevention

Tests alongside `InlineTaskProperties.tsx`, `PropertyText.tsx`, `PropertyUserStack.tsx`, and `usePropertyEntityDisplay.tsx` cover update stability.

## Prior art

None found.
