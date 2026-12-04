---
pr: 13219
title: "fix(drive): keep each New menu choice on one line"
date: 2026-12-03
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/ui/components/CreationMenus.docs.tsx"
  - "apps/web/src/components/view-shell/CreateMenuItem.tsx"
  - "apps/web/src/features/drive-view/drive-create-menu.tsx"
  - "docs/agent-guide/files.md"
severity: user-facing
source: backfilled
---

# fix(drive): keep each New menu choice on one line

[#13219](https://github.com/macro-inc/macro/pull/13219), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The Drive New menu stacked a wrapping description under every title, so the menu was taller than the file list next to it. This redoes #8894, which was closed without merging; its diff applies to current `main` unchanged.

## Fix

Each Drive choice is one row: a sidebar-sized icon, the title, then the description. The menu is 32rem wide, which fits the current descriptions at 12px. On a narrower window the description truncates instead of wrapping. The description uses placeholder ink so it sits behind the title. Other New menus still stack an extra-muted description under a 20px icon.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
