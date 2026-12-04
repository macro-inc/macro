---
pr: 10159
title: "fix(markdown): hide block drag handles from editors in background tabs"
date: 2026-11-09
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/draggable-block/draggableBlockPlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/draggable-block/draggableBlockPlugin.ts"
severity: user-facing
source: backfilled
---

# fix(markdown): hide block drag handles from editors in background tabs

[#10159](https://github.com/macro-inc/macro/pull/10159), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

In the desktop app, block drag handles (⋮⋮) appeared over unrelated UI, such as channel messages. The drag-handle plugin tracks mouse moves on the whole document and only checks whether the cursor falls inside its editor's rect. Desktop tabs keep background tabs mounted in an inert, `content-visibility:hidden` layer. So a document open in another tab still reports its layout, and its handle drew over whatever the visible tab shows in that area.

## Fix

- Skip hover tracking for editors inside an inert subtree.
- Add a plugin test: the handle shows for a normal editor and stays hidden for one inside an inert layer.

Macro agent session: https://macro.com/app/agent/4176819e-4e9d-562b-a7af-59cd83a051d8

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/draggable-block/draggableBlockPlugin.test.ts`

## Prior art

_not recorded_
