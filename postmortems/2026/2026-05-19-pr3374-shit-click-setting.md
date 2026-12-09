---
pr: 3374
title: "fix(ui): shit click setting"
date: 2026-05-19
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix(ui): shit click setting

[#3374](https://github.com/macro-inc/macro/pull/3374), merged 2026-05-19.

## Symptom

Shift-clicking the sidebar Settings button did not open a separate split.

## Root cause

`SidebarActionButton` exposed a click callback without the mouse event, so Settings could not inspect the Shift modifier.

## Fix

`sidebar.tsx` passes the event through and opens Settings in a new split on Shift-click when the layout can append one. A regular click still uses the settings toggle.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
