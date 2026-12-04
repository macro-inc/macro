---
pr: 6611
title: "fix(task): use correct prio icons"
date: 2026-09-18
area: "task"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/views/tasks/TaskListHeader.tsx"
  - "apps/web/src/features/property/component/propertyValue/PropertyValueIcon.tsx"
severity: user-facing
source: enriched
---

# fix(task): use correct prio icons

[#6611](https://github.com/macro-inc/macro/pull/6611), merged 2026-09-18.

## Symptom

Task priority values and the task priority sort header used generic glyphs.

## Root cause

`TaskListHeader.tsx` and `PropertyValueIcon.tsx` imported Phosphor icons for priority.

## Fix

Both components switch to the shared wide priority assets. The high-priority glyph is now consistent across the header and property values.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6537](https://github.com/macro-inc/macro/pull/6537): Restored custom task status icons in the same two components.
