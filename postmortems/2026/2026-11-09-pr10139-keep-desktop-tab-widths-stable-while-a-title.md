---
pr: 10139
title: "fix(tabs): keep desktop tab widths stable while a title changes"
date: 2026-11-09
area: "tabs"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/tab-layout/DesktopTabStrip.tsx"
severity: user-facing
source: enriched
---

# fix(tabs): keep desktop tab widths stable while a title changes

[#10139](https://github.com/macro-inc/macro/pull/10139), merged 2026-11-09.

## Symptom

Editing a document title resized its desktop tab strip on every keystroke.

## Root cause

`DesktopTabStrip.tsx` sized the list from the titles' intrinsic widths instead of the tab flex basis.

## Fix

The strip computes its width from the tabs' basis and gaps. Tabs use the full basis when there is room and shrink evenly under width constraints.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#9364](https://github.com/macro-inc/macro/pull/9364): Earlier desktop tab sizing change that defined the browser-style basis.
