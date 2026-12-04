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
source: backfilled
---

# fix(drive): show nested folders on touch

[#10118](https://github.com/macro-inc/macro/pull/10118), merged 2026-11-08.

## Symptom

_not recorded_

## Root cause

On a touch device the Drive sidebar never opens, so Folders was a flat list sorted by last modified, created, or viewed. Nested folders could not be browsed as a hierarchy, and an open folder had no path back to its parent.

## Fix

When the device is primarily touch and the sidebar is off screen (collapsed or an overlay), the folder overview renders the same name-ordered tree the sidebar uses. Tapping a name opens that folder. The expand control reveals child folders without leaving the overview. Inside a folder, a path under the pills lists Folders and each ancestor.

```
Folders pill
  └─ name-ordered tree (search)
       tap name → folder contents
       expand   → children stay in the tree
       path     → Folders / parent / current
```

A docked sidebar keeps the date-sorted folder list beside the tree.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
