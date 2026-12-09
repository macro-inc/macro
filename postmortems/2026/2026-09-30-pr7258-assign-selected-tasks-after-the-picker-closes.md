---
pr: 7258
title: "fix(projects): assign selected tasks after the picker closes"
date: 2026-09-30
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/features/projects/views/project-picker.test.tsx"
  - "apps/web/src/features/projects/views/project-picker.tsx"
severity: user-facing
source: enriched
---

# fix(projects): assign selected tasks after the picker closes

[#7258](https://github.com/macro-inc/macro/pull/7258), merged 2026-09-30.

## Symptom

Using Set project with multiple tasks showed a failure toast and did not send the assignment mutation.

## Root cause

The picker closed before reading task IDs owned by a Solid `Show`. Closing unmounted that owner and made the next read throw a stale-value error.

## Fix

Copy `props.taskIds` before closing `ProjectPicker`. Pass the snapshot to `assignTasks` after close.

## How it was found

_not recorded_

## Prevention

Add an unmounting multi-select regression case in `features/projects/views/project-picker.test.tsx`.

## Prior art

None found.
