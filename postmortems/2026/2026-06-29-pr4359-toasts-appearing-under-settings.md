---
pr: 4359
title: "fix: toasts appearing under settings"
date: 2026-06-29
area: "repo"
crates: []
paths:
  - "js/app/packages/app/index.css"
severity: user-facing
source: backfilled
---

# fix: toasts appearing under settings

[#4359](https://github.com/macro-inc/macro/pull/4359), merged 2026-06-29.

## Symptom

_not recorded_

## Root cause

The app generates Tailwind `z-*` utilities from two sources:

1. The legacy `tailwind-plugins/zIndex.ts` plugin, which derives utilities from the relative scale in `stackingContext.ts` (low values, e.g. `z-toast-region` = 29).
2. The `@theme { --z-index-*: … }` block in `packages/app/index.css`, which the modal layer was migrated onto (`z-modal` = 110, `z-modal-content` = 120, `z-action-menu` = 150, `z-tool-tip` = 200).

When both systems define the same class, the `@theme` value wins. The modal layer moved to the `@theme` scale, but `toast-region` was never given a `@theme` entry — so `z-toast-region` fell through to the plugin's value of **29**, well below the modal's **110**.

With a normal centered modal the bottom-right toasts still peeked out beside it, so this went unnoticed. The full-screen Settings `Dialog` (`fullscreen` → `inset-0` at `z-modal`) covers the entire viewport, hiding the toasts completely.

## Fix

Toasts rendered *behind* the new full-screen Settings panel, making them invisible to the user. This makes them render on top.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
