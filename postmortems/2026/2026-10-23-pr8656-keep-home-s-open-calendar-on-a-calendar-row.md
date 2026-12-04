---
pr: 8656
title: "fix(calendar): keep Home's open calendar on a calendar row"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/home-calendar-preview.test.ts"
  - "apps/web/src/features/home/home-calendar-preview.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(calendar): keep Home's open calendar on a calendar row

[#8656](https://github.com/macro-inc/macro/pull/8656), merged 2026-10-23.

## Symptom

Opening a calendar row in Home could retarget another Calendar split while Home's own
calendar preview continued showing the previous event.

## Root cause

 `useHomeCalendarPreview` checked for another open Calendar split before checking
whether Home already had an inline calendar.

## Fix

`apps/web/src/features/home/home-calendar-preview.ts` retargets the open inline calendar
first. It reuses a separate split when the inline calendar is closed and records the
selected destination.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/home/home-calendar-preview.test.ts` tests an open Home calendar
alongside a separate Calendar split.

## Prior art

- [#8640](https://github.com/macro-inc/macro/pull/8640): Adds reuse of an already-open Calendar split for calendar rows.
