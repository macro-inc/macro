---
pr: 9239
title: "fix(tasks): pin due date by default"
date: 2026-10-30
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/constants.ts"
  - "apps/web/src/features/task-composer/primitives/task-composer.ts"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(tasks): pin due date by default

[#9239](https://github.com/macro-inc/macro/pull/9239), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Due dates are not visible below task titles by default, so the property must be pinned manually.

## Fix

- Add Due Date to the default task pins alongside Status, Priority, and Assignees.
- Preserve saved pin lists, including explicitly empty lists, and allow Due Date to be unpinned.
- Update the Tasks and Documents guides to describe the defaults and saved-pin behavior.
- Restore the task composer's missing `isTouchDevice` import in a separate commit to fix the integration typecheck failure.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
