---
pr: 6535
title: "fix(app-views): persist inner sidebar preferred width to stop jumping on resize"
date: 2026-09-17
area: "app-views"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "apps/web/src/components/view-shell/view-shell-layout.ts"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: enriched
---

# fix(app-views): persist inner sidebar preferred width to stop jumping on resize

[#6535](https://github.com/macro-inc/macro/pull/6535), merged 2026-09-17.

## Symptom

Dragging a view's inner sidebar to a preferred width could be undone by the next resize of its containing split.

## Root cause

`Aside` in `ViewShell.tsx` reapplied configured sizing without preserving the user's width preference and the associated main-content width.

## Fix

`ViewShell.tsx` records the resized width and uses it as the preferred target on subsequent container resizes. The layout can shrink the sidebar in tight space and restore the preference when space returns.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/view-shell/ViewShell.test.tsx` adds coverage for retaining the resized sidebar preference through container changes.

## Prior art

None found.
