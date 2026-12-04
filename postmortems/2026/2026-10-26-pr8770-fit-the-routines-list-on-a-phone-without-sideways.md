---
pr: 8770
title: "fix(routines): fit the routines list on a phone without sideways scroll"
date: 2026-10-26
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/SearchBar.tsx"
  - "apps/web/src/features/routines/components/routine-row.tsx"
  - "apps/web/src/features/routines/components/routines-list.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(routines): fit the routines list on a phone without sideways scroll

[#8770](https://github.com/macro-inc/macro/pull/8770), merged 2026-10-26.

## Symptom

Routines scrolled horizontally on phones and displayed a keyboard shortcut hint on touch.

## Root cause

The routine list kept its desktop grid and 740 px minimum width, and the shared `SearchBar` always rendered the hint.

## Fix

`routines-list.tsx` and `routine-row.tsx` collapse the layout below 760 px, retaining accessible labels. `SearchBar.tsx` hides its shortcut hint on touch.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
