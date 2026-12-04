---
pr: 7442
title: "fix: add shadow to menus in light mode"
date: 2026-10-05
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/index.css"
severity: user-facing
source: enriched
---

# fix: add shadow to menus in light mode

[#7442](https://github.com/macro-inc/macro/pull/7442), merged 2026-10-05.

## Symptom

Light-mode dropdowns and popovers blended into the background.

## Root cause

The `menu-surface` utility in `apps/web/src/index.css` forced `shadow-none`.

## Fix

The utility adds `light-mode:shadow-menu`. Floating menu surfaces receive a shadow in light themes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
