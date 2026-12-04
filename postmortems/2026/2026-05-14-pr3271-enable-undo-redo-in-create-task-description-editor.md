---
pr: 3271
title: "fix(task): enable undo/redo in create task description editor"
date: 2026-05-14
area: "task"
crates: []
paths:
  - "js/app/packages/block-md/component/ComposeTask.tsx"
severity: user-facing
source: enriched
---

# fix(task): enable undo/redo in create task description editor

[#3271](https://github.com/macro-inc/macro/pull/3271), merged 2026-05-14.

## Symptom

Undo and redo shortcuts had no effect in the new-task description editor.

## Root cause

`ComposeTask.tsx` omitted `.withHistory()` from the editor builder, so Lexical history was never registered.

## Fix

Add `.withHistory()` to the task description editor's builder chain. The editor can now handle undo and redo through the same history plugin as the Markdown editors.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
