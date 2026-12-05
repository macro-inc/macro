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
source: enriched
---

# fix(web): keep task composer tags aligned to the title's first line

[#6068](https://github.com/macro-inc/macro/pull/6068), merged 2026-08-31.

## Symptom

The task composer's tag pill shifted down toward the middle of a wrapped title.

## Root cause

`ComposeTask.tsx` centered the controls against the complete title row, so the editor's height determined the controls' vertical position.

## Fix

The title row aligns to the top, and `ComposeTaskTitleEditor` uses a fixed line height with paragraph margins removed. `COMPOSER_TITLE_LINE_CLASS` centers leading controls within the first line's height.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
