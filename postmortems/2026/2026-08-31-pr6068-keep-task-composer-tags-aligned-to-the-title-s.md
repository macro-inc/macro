---
pr: 6068
title: "fix(web): keep task composer tags aligned to the title's first line"
date: 2026-08-31
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/ComposeTask.tsx"
  - "apps/web/src/features/channel/Input/TaskComposer.tsx"
  - "apps/web/src/features/property/tags/EntityRowTags.tsx"
  - "apps/web/src/features/property/tags/TagPicker.tsx"
severity: user-facing
source: backfilled
---

# fix(web): keep task composer tags aligned to the title's first line

[#6068](https://github.com/macro-inc/macro/pull/6068), merged 2026-08-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The title row centered the inline tags pill against the whole title, so a title that wrapped onto several lines dragged the pill down to the middle of the block. Align the row to the top and pin the title's line box with an explicit `text-xl/7`, dropping the editor theme's paragraph margins so the first line starts at the top of the editor. Leading controls now sit in an h-7 wrapper that matches that line box, keeping them on the first line no matter how long the title gets.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
