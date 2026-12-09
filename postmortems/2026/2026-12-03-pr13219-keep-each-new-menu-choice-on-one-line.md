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
source: enriched
---

# fix(drive): keep each New menu choice on one line

[#13219](https://github.com/macro-inc/macro/pull/13219), merged 2026-12-03.

## Symptom

The Drive New menu used tall rows with descriptions that wrapped under each name.

## Root cause

The Drive menu used `CreateMenuItem`'s stacked description layout at its existing width.

## Fix

Add a `singleLine` option and use it in Drive's New menus. Widen the menu and truncate descriptions when the available width is smaller.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8894](https://github.com/macro-inc/macro/pull/8894): proposed the same one-line menu change and closed before merging.
