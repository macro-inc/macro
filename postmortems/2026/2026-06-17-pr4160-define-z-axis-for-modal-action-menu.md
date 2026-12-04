---
pr: 4160
title: "fix(modal): define z axis for modal action menu"
date: 2026-06-17
area: "modal"
crates: []
paths:
  - "js/app/packages/app/index.css"
severity: user-facing
source: enriched
---

# fix(modal): define z axis for modal action menu

[#4160](https://github.com/macro-inc/macro/pull/4160), merged 2026-06-17.

## Symptom

Dropdowns opened from modal content could render beneath the modal.

## Root cause

The app's stacking variables lacked a layer for `z-action-menu`.

## Fix

`js/app/packages/app/index.css` assigns `--z-index-action-menu` a value of 150. That
places action menus above modal content and below tooltips.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
