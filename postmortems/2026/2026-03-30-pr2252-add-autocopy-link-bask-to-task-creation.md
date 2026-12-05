---
pr: 2252
title: "fix(tasks): add autocopy link bask to task creation"
date: 2026-03-30
area: "tasks"
crates: []
paths:
  - "js/app/packages/block-md/component/ComposeTask.tsx"
  - "js/app/packages/core/component/Toast/Toast.tsx"
severity: user-facing
source: enriched
---

# fix(tasks): add autocopy link bask to task creation

[#2252](https://github.com/macro-inc/macro/pull/2252), merged 2026-03-30.

## Symptom

Creating a task did not automatically copy its link to the clipboard.

## Root cause

In `ComposeTask.tsx`, `showTaskCreatedToast` did not write the newly created task URL to the clipboard.

## Fix

Build the task URL and attempt to copy it before displaying the task-created toast. Show copy success in the toast or a failure toast if the clipboard write fails, and let `Toast.tsx` render custom content from a callback.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
