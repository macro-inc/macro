---
pr: 1258
title: "fix(desktop): reach, switch, rename and close title-bar tabs by keyboard"
date: 2026-12-12
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/tab-layout/DesktopTabStrip.tsx"
  - "apps/web/src/components/app/tab-layout/tests/desktop-tab-strip.test.tsx"
  - "postmortems/2026/2026-12-12-pr1258-reach-switch-rename-and-close-title-bar-tabs-by-keyboard.md"
severity: user-facing
source: written
---

# fix(desktop): reach, switch, rename and close title-bar tabs by keyboard

[#1258](https://github.com/macro-inc/macro-internal/pull/1258).

## Symptom

Keyboard and screen-reader users could not focus a desktop title-bar tab, so
they could not switch to it, open its menu, rename it or close it.

## Root cause

The strip declared `role="tablist"`/`role="tab"` but each tab was a `div`
with only click, double-click and middle-click handlers: no `tabIndex`, no
key handling. Rename (#802) was added as double-click only.

## Fix

Roving `tabIndex` (0 on the active tab) and a key handler on each tab:
arrows/Home/End move focus, Enter/Space switch, F2 renames and returns focus
to the tab, Delete closes. Keys from the name field and modified keys are left
alone; the close button leaves the Tab order.

## How it was found

Code reading of `DesktopTabStrip.tsx`.

## Prevention

`desktop-tab-strip.test.tsx` mounts the strip on a real tab manager and drives
it by keyboard; it fails on the old component.

## Prior art

- #927, #631: controls added with mouse handlers only; the keyboard path came
  later. Same lesson: give a `role` its keyboard contract when adding it.
