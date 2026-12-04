---
pr: 12067
title: "fix(properties): show custom select option names instead of their ids"
date: 2026-11-25
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/extractors-property/property-helpers.test.ts"
  - "apps/web/src/features/entity/extractors-property/property-helpers.ts"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/types.ts"
  - "apps/web/src/features/property/utils/select-options.ts"
  - "apps/web/src/lib/queries/properties/entity.test.tsx"
  - "apps/web/src/lib/queries/properties/entity.ts"
severity: user-facing
source: backfilled
---

# fix(properties): show custom select option names instead of their ids

[#12067](https://github.com/macro-inc/macro/pull/12067), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Every one of those surfaces reads an item's properties through `useEntityPropertiesQuery`. Its GraphQL branch maps `GraphqlProperty`, which carries a select's option IDs and no options. `soupPropertyToProperty` attaches Status and Priority options from the built-in table, so only those got names; every other select fell through `formatOptionValueById` to the ID. The hook's REST branch was never affected, because the properties service returns each select's options with it.

## Fix

`useEntityPropertiesQuery` now gives a custom select its definition's options, the same way Status and Priority get theirs where they are mapped. The options come from the list of every definition the viewer can see (`useListPropertiesQuery`, `scope: 'all'`, options included, no entity type). Item actions, hotkeys and the activity feed already keep that query and cache key loaded on every task page, so it normally costs no new request.

- `withDefinitionOptions` (in `property/utils/select-options.ts`, beside the Project status precedent) adds options only to selects that have none, and returns the same array when nothing changes, so rows keep their identity.
- The definitions list is read only when an item has such a select, and only on the GraphQL branch.
- Tags are stored as select properties too, but they take their names from the tag sets, not from options. `soupPropertyToProperty` now marks them (`isTag`, set only for TAG definitions), and the hook leaves them out, so a tagged item never reads the list or waits for it.
- Until that list first answers, the hook keeps the item's properties back (`data` undefined, `isLoading` true). Otherwise a cold open would show the IDs for a moment before the names; the list isn't persisted across reloads. If the list read fails, the values show as they are rather than not at all.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/extractors-property/property-helpers.test.ts`
- `apps/web/src/lib/queries/properties/entity.test.tsx`

## Prior art

_not recorded_
