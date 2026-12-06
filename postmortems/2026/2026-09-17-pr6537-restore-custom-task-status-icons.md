---
pr: 6537
title: "fix(icons): restore custom task status icons"
date: 2026-09-17
area: "icons"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/views/tasks/TaskListHeader.tsx"
  - "apps/web/src/features/property/component/propertyValue/PropertyValueIcon.tsx"
severity: user-facing
source: enriched
---

# fix(icons): restore custom task status icons

[#6537](https://github.com/macro-inc/macro/pull/6537), merged 2026-09-17.

## Symptom

Task status appeared with generic icons in the task header and property controls.

## Root cause

`TaskListHeader.tsx` and `PropertyValueIcon.tsx` imported generic Phosphor glyphs for task statuses.

## Fix

The two components switch the relevant imports to the custom task status assets. The task sort header uses the same in-progress glyph as property values.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
