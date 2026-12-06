---
pr: 6516
title: "fix(tasks-view): wrong tags context position"
date: 2026-09-16
area: "tasks-view"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/drive-view.tsx"
  - "apps/web/src/features/tasks-view/tasks-view.tsx"
severity: user-facing
source: enriched
---

# fix(tasks-view): wrong tags context position

[#6516](https://github.com/macro-inc/macro/pull/6516), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

`DriveDetailView` was mounted without the view's tag-set provider. In Tasks, the metadata provider was inside `TasksViewRoot`, below `TasksViewProvider`.

## Fix

`drive-view.tsx` wraps its detail in `TagSetsProvider` with the view's tag sets. `tasks-view.tsx` places `ListEntityMetadataQueryProvider` above the tasks state and root.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
