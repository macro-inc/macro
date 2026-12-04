---
pr: 10118
title: "fix(drive): show nested folders on touch"
date: 2026-11-08
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewSidebar.tsx"
  - "apps/web/src/features/drive-view/views/drive-folder-hierarchy.tsx"
  - "apps/web/src/features/drive-view/views/drive-header.tsx"
  - "apps/web/src/features/drive-view/views/drive-mobile-tabs.tsx"
  - "apps/web/src/features/drive-view/views/drive-workspace.tsx"
  - "docs/agent-guide/files.md"
severity: user-facing
source: enriched
---

# fix(drive): show nested folders on touch

[#10118](https://github.com/macro-inc/macro/pull/10118), merged 2026-11-08.

## Symptom

Touch users could only browse a flat folder list when the Drive sidebar was off screen. Open folders had no parent breadcrumb.

## Root cause

The folder hierarchy lived in the sidebar, and the touch content header did not render the path.

## Fix

`drive-folder-hierarchy.tsx` supplies the shared searchable tree on the touch overview and displays a folder path inside open folders. `drive-header.tsx` renders that path and uses name ordering for the hierarchy.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
