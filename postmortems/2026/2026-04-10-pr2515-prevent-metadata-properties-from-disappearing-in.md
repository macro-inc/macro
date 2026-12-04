---
pr: 2515
title: "fix(properties): prevent metadata properties from disappearing in task view"
date: 2026-04-10
area: "properties"
crates: []
paths:
  - "js/app/packages/queries/properties/entity.ts"
  - "js/app/packages/queries/properties/keys.ts"
severity: user-facing
source: enriched
---

# fix(properties): prevent metadata properties from disappearing in task view

[#2515](https://github.com/macro-inc/macro/pull/2515), merged 2026-04-10.

## Symptom

Mentioning a task in a channel input could make Owner and timestamp properties disappear
from the task sidebar.

## Root cause

`PropertiesView` and `InlineTaskProperties` shared a query key despite using different
values of `includeMetadata`. The inline refetch could overwrite the sidebar's
metadata-bearing result.

## Fix

`js/app/packages/queries/properties/keys.ts` and `entity.ts` include `includeMetadata`
in the fetch key while retaining a shared invalidation prefix. Optimistic updates also
spread the full cached entity so unrelated fields survive.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
