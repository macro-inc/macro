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
source: backfilled
---

# fix(properties): prevent metadata properties from disappearing in task view

[#2515](https://github.com/macro-inc/macro/pull/2515), merged 2026-04-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- The entity properties query key did not include `includeMetadata`, so `PropertiesView` (`includeMetadata=true`) and `InlineTaskProperties` (`includeMetadata=false`) shared the same cache entry. When a task mention was inserted in a channel input, `InlineTaskProperties` triggered a refetch with `includeMetadata=false`, overwriting the cache and dropping metadata properties (Owner, Created At, Last Updated) from the task sidebar.
- Include `includeMetadata` in the query key so both variants are cached independently. When omitted (for invalidation), the key acts as a prefix matching both variants.
- Spread full entity data in optimistic updates to prevent field loss during soup cache merges.

## How it was found

_not recorded_

## Prevention

- [ ] Open a task with properties panel visible (Owner, Created At, etc.)
- [ ] Open the Channels split for that task
- [ ] Insert the task as a mention in a channel input box
- [ ] Verify Owner and other metadata properties remain visible in the task sidebar
- [ ] Verify editing task properties (Status, Priority, Assignees) still works correctly with optimistic updates

## Prior art

_not recorded_
