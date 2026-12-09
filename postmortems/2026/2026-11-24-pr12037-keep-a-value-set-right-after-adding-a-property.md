---
pr: 12037
title: "fix(properties): keep a value set right after adding a property"
date: 2026-11-24
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.tsx"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/context/PropertiesContext.test.tsx"
  - "apps/web/src/features/property/context/PropertiesContext.tsx"
  - "apps/web/src/lib/queries/properties/graphql/entity.test.ts"
  - "apps/web/src/lib/queries/properties/graphql/entity.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(properties): keep a value set right after adding a property

[#12037](https://github.com/macro-inc/macro/pull/12037), merged 2026-11-24.

## Symptom

On a slow connection, creating a property could return to the picker instead of opening its value field. A value entered afterward could be overwritten by the delayed add.

## Root cause

The add wrote an empty value in a separate request. It could arrive after the set request, and the picker waited for the add before offering editing.

## Fix

Open the value editor optimistically and sequence its value write after the add in the property context and GraphQL entity query layer. In `InlineTaskProperties.tsx`, defer pinning until the assignment has its real ID.

## How it was found

The PR body reproduces the issue by delaying the add for 12 seconds.

## Prevention

`PropertiesContext.test.tsx` and `graphql/entity.test.ts` cover sequencing, and `InlineTaskProperties.test.tsx` covers pinning after the ID is assigned.

## Prior art

None found.
