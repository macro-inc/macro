---
pr: 6507
title: "fix(new-layout): consistent header height, mobile drive, top bar tweaks"
date: 2026-09-16
area: "new-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/PreviewPanel.tsx"
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/view-shell/MobileFilterDrawer.tsx"
  - "apps/web/src/components/view-shell/ViewBreadcrumbs.tsx"
  - "apps/web/src/features/drive-view/core/location-label.ts"
  - "apps/web/src/features/drive-view/drive-view.tsx"
  - "apps/web/src/features/drive-view/views/drive-layout.tsx"
  - "apps/web/src/features/email-view/components/EmailControls.tsx"
  - "apps/web/src/features/inbox-view/components/InboxFilters.tsx"
  - "apps/web/src/features/tasks-view/components/TasksDetailView.tsx"
  - "docs/AGENT_GUIDE/navigation.md"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "docs/AGENT_GUIDE/tasks.md"
severity: user-facing
source: enriched
---

# fix(new-layout): consistent header height, mobile drive, top bar tweaks

[#6507](https://github.com/macro-inc/macro/pull/6507), merged 2026-09-16.

## Symptom

App headers used inconsistent heights.

## Root cause

_not recorded_

## Fix

Use a fixed-height bordered header in `PreviewPanel.tsx` and update the shared split header and file menu. Adjust the mobile drive layout and its top-bar and filter controls.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
