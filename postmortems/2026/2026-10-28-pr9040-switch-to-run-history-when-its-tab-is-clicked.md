---
pr: 9040
title: "fix(routines): switch to Run History when its tab is clicked"
date: 2026-10-28
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitHeaderContextMenu.tsx"
severity: user-facing
source: enriched
---

# fix(routines): switch to Run History when its tab is clicked

[#9040](https://github.com/macro-inc/macro/pull/9040), merged 2026-10-28.

## Symptom

Clicking a routine's Run History tab left Overview selected, and arrow keys could not reach Run History.

## Root cause

`SplitHeaderContextMenu` wrapped the tab triggers in the menu's DOM collection. The tab root therefore saw the wrong collection.

## Fix

`SplitHeaderContextMenu.tsx` captures the enclosing collection and supplies it again around the header children. The tab triggers register with their Tabs root.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
