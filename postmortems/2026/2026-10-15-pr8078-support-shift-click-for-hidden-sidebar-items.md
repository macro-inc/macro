---
pr: 8078
title: "fix(sidebar): support shift-click for hidden sidebar items"
date: 2026-10-15
area: "sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/sidebar-next/more-menu.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): support shift-click for hidden sidebar items

[#8078](https://github.com/macro-inc/macro/pull/8078), merged 2026-10-15.

## Symptom

Shift-clicking a hidden item in the sidebar More menu opened it in the current split.

## Root cause

`navigateToItem` passed a fixed false modifier because the selection callback did not receive the input event.

## Fix

`more-menu.tsx` captures Shift before selection and passes that state to navigation so hidden items support the new-split gesture.

## How it was found

A browser check exercised both regular clicks and Shift-clicks on hidden entries.

## Prevention

No new regression test added.

## Prior art

None found.
