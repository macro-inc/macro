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
source: enriched
---

# fix(markdown): hide block drag handles from editors in background tabs

[#10159](https://github.com/macro-inc/macro/pull/10159), merged 2026-11-09.

## Symptom

An editor's block drag handle could appear over unrelated UI in the foreground desktop tab.

## Root cause

`draggableBlockPlugin.ts` listened for document-wide pointer movement and used the editor rectangle even when its background tab was inert.

## Fix

In `registerDraggableBlock`, clear hover and return when the editor root is inside an inert subtree. Parked editors no longer render their handles over the active tab.

## How it was found

_not recorded_

## Prevention

`draggableBlockPlugin.test.ts` compares a visible editor with one inside an inert layer.

## Prior art

None found.
