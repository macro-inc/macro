---
pr: 3482
title: "fix(md): add better vertical bounds checking for draggable block plugin"
date: 2026-05-22
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/misc/DraggableBlockMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/draggable-block/draggableBlockPlugin.ts"
severity: user-facing
source: enriched
---

# fix(md): add better vertical bounds checking for draggable block plugin

[#3482](https://github.com/macro-inc/macro/pull/3482), merged 2026-05-22.

## Symptom

A Markdown block handle could target content beyond the visible vertical bounds of the editor.

## Root cause

`registerDraggableBlock` did not account for the clipping bounds of the nearest scrollable ancestor.

## Fix

`draggableBlockPlugin.ts` locates that ancestor and uses its client rectangle to check the pointer and target block. It rejects targets above the visible range.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
