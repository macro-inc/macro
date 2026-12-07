---
pr: 6523
title: "fix(web): task, drive, and email views ui/ux issues"
date: 2026-09-16
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/features/drive-view/components/DriveBreadcrumbs.tsx"
  - "apps/web/src/features/drive-view/drive-view.tsx"
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/features/tasks-view/components/TasksDetailView.tsx"
  - "apps/web/src/features/tasks-view/components/TasksHeader.tsx"
  - "apps/web/src/features/tasks-view/tasks-view.tsx"
severity: user-facing
source: enriched
---

# fix(web): task, drive, and email views ui/ux issues

[#6523](https://github.com/macro-inc/macro/pull/6523), merged 2026-09-16.

## Symptom

The split header could show a Return to Drive control for content outside Drive. Email and Tasks headers also used separate layouts.

## Root cause

`SplitDriveReturnButton` keyed visibility only on the source list, without checking current split content.

## Fix

Gate the return control on Drive-compatible content in `SplitHeader.tsx`. Add folder actions to `DriveBreadcrumbs.tsx` and update the Email and Tasks headers and detail views to use the view shell layout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
