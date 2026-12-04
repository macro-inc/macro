---
pr: 5185
title: "fix(split-layout): route same-split popover navigations to the active split"
date: 2026-07-26
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/layout.ts"
severity: user-facing
source: backfilled
---

# fix(split-layout): route same-split popover navigations to the active split

[#5185](https://github.com/macro-inc/macro/pull/5185), merged 2026-07-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Same-split navigation issued from inside a popover resolved to the popover's stub `SplitPanelContext` handle, whose `replace()` is a no-op, so the task composer's toast "Open" (and mention/link clicks in its description editor) did nothing while "Open in new split" worked. Treat a popover source handle as handle-less in `useSplitLayout().openWithSplit` so it falls back to the active split — matching command-menu/sidebar behavior — while real panels keep their Preview Pair routing.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
