---
pr: 3041
title: "fix(kommand): don't auto-focus search row at top"
date: 2026-05-04
area: "kommand"
crates: []
paths:
  - "js/app/packages/app/component/command/CommandMenu.tsx"
severity: user-facing
source: backfilled
---

# fix(kommand): don't auto-focus search row at top

[#3041](https://github.com/macro-inc/macro/pull/3041), merged 2026-05-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Search row stays at the top of Cmd+K, but selection now lands on the first real result when one exists, so the search row no longer steals focus by default. Arrow up to reach it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
