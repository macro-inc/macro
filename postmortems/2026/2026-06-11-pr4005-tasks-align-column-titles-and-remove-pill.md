---
pr: 4005
title: "fix(style): tasks - align column titles and remove pill outlines on i\u2026"
date: 2026-06-11
area: "style"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/views/tasks/TaskListHeader.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/tasks/list-property-value.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/tasks/task-grid-layout.tsx"
  - "js/app/packages/entity/src/extractors-property/entity-key-properties.tsx"
  - "js/app/packages/property/src/extractors/PropertyUserStack.tsx"
severity: user-facing
source: enriched
---

# fix(style): tasks - align column titles and remove pill outlines on i…

[#4005](https://github.com/macro-inc/macro/pull/4005), merged 2026-06-11.

## Symptom

Task column headings did not line up with their row contents, and compact property icons still had pill styling.

## Root cause

`TaskListHeader.tsx` used less horizontal inset than the rows and did not mirror the compact property alignment.

## Fix

Match the header grid inset to the rows and align the headers with the property content in both widths. Update compact property rendering in the task grid to center icons and remove pill styling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
