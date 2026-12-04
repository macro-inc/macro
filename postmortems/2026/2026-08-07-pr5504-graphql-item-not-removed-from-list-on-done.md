---
pr: 5504
title: "fix(soup): graphql item not removed from list on done"
date: 2026-08-07
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
severity: user-facing
source: enriched
---

# fix(soup): graphql item not removed from list on done

[#5504](https://github.com/macro-inc/macro/pull/5504), merged 2026-08-07.

## Symptom

Marking a GraphQL Soup item done could leave it in the list.

## Root cause

The done resolver only used notifications in the global query, which might not have paginated far enough to contain the selected item.

## Fix

In `resolveMarkEntitiesDoneVariables`, prefer the GraphQL row's attached notifications and fall back to the global query. This lets the operation include the notification IDs already present on the row.

## How it was found

_not recorded_

## Prevention

Add a test in `features/next-soup/utils.test.ts` that resolves the row's attached notification with an empty global source.

## Prior art

None found.
