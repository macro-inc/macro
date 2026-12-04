---
pr: 3509
title: "fix(task-compose): fix tab nav and max height"
date: 2026-05-22
area: "task-compose"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/components/PopoverSplitRenderer.tsx"
  - "js/app/packages/block-md/component/ComposeTask.tsx"
  - "js/app/packages/block-md/component/InlinePropertyValue.tsx"
  - "js/app/packages/core/component/HoverCard.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/await/awaitPlugin.ts"
  - "js/app/packages/core/component/UserIcon.tsx"
  - "js/app/packages/property/src/core/Root.tsx"
severity: user-facing
source: enriched
---

# fix(task-compose): fix tab nav and max height

[#3509](https://github.com/macro-inc/macro/pull/3509), merged 2026-05-22.

## Symptom

Tabbing from the task editor could land on the wrong control when the editor was absent from the tabbable list.

## Root cause

`ComposeTask.tsx` used relative index arithmetic even when the lookup returned a negative index.

## Fix

The tab handler uses the list's first or last item as the fallback, based on direction. `PopoverSplitRenderer.tsx` also caps content at `75vh` and offsets the popup for the virtual keyboard.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
