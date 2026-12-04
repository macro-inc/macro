---
pr: 6526
title: "fix(drive): hide broken search and add ctx menus"
date: 2026-09-16
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/features/drive-view/components/drive-navigation.tsx"
  - "apps/web/src/features/drive-view/components/folder-tree.tsx"
  - "apps/web/src/features/drive-view/drive-folder-actions.tsx"
  - "apps/web/src/features/drive-view/drive-view.tsx"
  - "apps/web/src/features/drive-view/views/drive-layout.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(drive): hide broken search and add ctx menus

[#6526](https://github.com/macro-inc/macro/pull/6526), merged 2026-09-16.

## Symptom

The Drive view exposed a broken search control and lacked folder context actions.

## Root cause

_not recorded_

## Fix

Hide the search control and add folder context actions in the Drive navigation and folder tree components. Extend `SidebarOpenInSplitMenu` in `sidebar.tsx` with view-owned navigation callbacks and additional actions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
