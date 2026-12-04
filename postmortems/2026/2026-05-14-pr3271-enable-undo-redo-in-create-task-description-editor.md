---
pr: 3271
title: "fix(task): enable undo/redo in create task description editor"
date: 2026-05-14
area: "task"
crates: []
paths:
  - "js/app/packages/block-md/component/ComposeTask.tsx"
severity: user-facing
source: backfilled
---

# fix(task): enable undo/redo in create task description editor

[#3271](https://github.com/macro-inc/macro/pull/3271), merged 2026-05-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The compose task body editor was missing `.withHistory()` in its builder chain, so the Lexical history plugin never registered and cmd+z / shift+cmd+z had no effect inside the description field. Adding `.withHistory()` restores undo/redo to match the other markdown editors.

Closes [019e2752-3fca-7f35-84a3-c40672702d57](https://app.macro.com/component/document/019e2752-3fca-7f35-84a3-c40672702d57).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
