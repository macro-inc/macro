---
pr: 3041
title: "fix(kommand): don't auto-focus search row at top"
date: 2026-05-04
area: "kommand"
crates: []
paths:
  - "js/app/packages/app/component/command/CommandMenu.tsx"
severity: user-facing
source: enriched
---

# fix(kommand): don't auto-focus search row at top

[#3041](https://github.com/macro-inc/macro/pull/3041), merged 2026-05-04.

## Symptom

Opening Cmd+K selected the search action at the top even when a result was available below it.

## Root cause

`CommandMenuInner` selected index zero by default regardless of whether the first row was the search action.

## Fix

`CommandMenu.tsx` selects index one when the first row is Search and another row exists. It keeps index zero when Search is the only choice, and Search remains reachable by moving up.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
