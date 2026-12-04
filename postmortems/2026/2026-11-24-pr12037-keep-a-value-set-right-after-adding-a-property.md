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
source: backfilled
---

# fix(properties): keep a value set right after adding a property

[#12037](https://github.com/macro-inc/macro/pull/12037), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Creating a property from **Add property** and typing its value could fail on a slow connection. The picker went back to the list instead of opening the value field, and a value typed after re-picking the property was saved and then lost: the row read "Not set".

Adding a property was its own request, writing an empty value, and setting it was another. The picker waited for the first before opening the value field. If a value was saved while the add was still on its way, the add arrived last and cleared it.

With the add held back for 12 seconds, right after **Create**:

| Before | After |
| --- | --- |
| The list keeps showing the property's name | Its value field opens at once |
|  |  |

The value is then sent after the add and the server keeps it.

## Fix

- The side panel and the inline properties start the add and no longer make the picker wait for it, so the value field opens at once.
- `executeGraphqlEntityPropertyMutation`, the function every property save goes through, holds a save of a property until an add of that same property is answered, whether it succeeded or failed (`pendingAdds` in `lib/queries/properties/graphql/entity.ts`). The value is then sent after the add instead of being cleared by it. Saves of other properties are not held.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx`
- `apps/web/src/features/property/context/PropertiesContext.test.tsx`
- `apps/web/src/lib/queries/properties/graphql/entity.test.ts`

## Prior art

_not recorded_
