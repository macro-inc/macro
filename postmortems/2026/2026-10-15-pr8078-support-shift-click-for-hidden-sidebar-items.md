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
source: backfilled
---

# fix(sidebar): support shift-click for hidden sidebar items

[#8078](https://github.com/macro-inc/macro/pull/8078), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes shift-click behavior for hidden sidebar items (like "Calls" and "Reviews") that are accessed via the More menu. Previously, shift-clicking these items would always open them in the current split instead of a new split.

## How it was found

_not recorded_

## Prevention

✅ **Manually tested in Chrome at localhost:3000:**

1. Normal click on "Calls" → Opens in current split (replaces view)
2. Shift+click on "Reviews" → Opens in NEW split (two panels side-by-side)
3. Shift+click on "Calls" → Opens in NEW split (two panels side-by-side)
4. Verified splits display correctly with proper tabs and close buttons
5. No console errors during interactions

## Prior art

_not recorded_
