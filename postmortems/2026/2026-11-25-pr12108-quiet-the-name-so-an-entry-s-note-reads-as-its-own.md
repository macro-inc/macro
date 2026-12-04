---
pr: 12108
title: "fix(time-tracking): quiet the name so an entry's note reads as its own"
date: 2026-11-25
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/src/features/time-tracking/components/entry-list.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(time-tracking): quiet the name so an entry's note reads as its own

[#12108](https://github.com/macro-inc/macro/pull/12108), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A time entry's note sat at 15px in full ink under a 14px name in medium weight and full ink, so the two lines competed and the note did not read as belonging to its entry. The name is now muted at regular weight and the note is full ink at the row's 14px directly under the name line, with a little more room under a row that has a note; the span and "timer", the length, the menu and Show more are unchanged, in the task's Time popover, the phone Time sheet and a My week cell alike.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
