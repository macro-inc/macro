---
pr: 4686
title: "fix(tags): render tag chips as the leftmost meta accessory for all entity rows"
date: 2026-07-09
area: "tags"
crates: []
paths:
  - "js/app/packages/entity/src/composed/list-entity/wide-layout.tsx"
severity: user-facing
source: enriched
---

# fix(tags): render tag chips as the leftmost meta accessory for all entity rows

[#4686](https://github.com/macro-inc/macro/pull/4686), merged 2026-07-09.

## Symptom

In wide search rows for tasks, tag chips appeared after status, priority, and assignee controls.

## Root cause

`wide-layout.tsx` rendered tag components later in the row's metadata slot than the task-specific controls.

## Fix

The tag blocks move to the beginning of the metadata slot for documents, email, and chats. Task tag chips now share the leftmost accessory position.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4648](https://github.com/macro-inc/macro/pull/4648): preceded this adjustment to tag-chip placement.
