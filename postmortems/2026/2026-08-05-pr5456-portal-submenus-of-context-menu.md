---
pr: 5456
title: "fix(context-menu): portal submenus of context menu"
date: 2026-08-05
area: "context-menu"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/ContextMenu.tsx"
severity: user-facing
source: enriched
---

# fix(context-menu): portal submenus of context menu

[#5456](https://github.com/macro-inc/macro/pull/5456), merged 2026-08-05.

## Symptom

_not recorded_

## Root cause

`ContextMenuContent` rendered submenu content in place while the main menu used the portal path.

## Fix

`ContextMenu.tsx` wraps `ContextMenu.SubContent` in `ContextMenu.Portal` and attaches `contentRef`. The submenu now renders through the context menu portal.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
