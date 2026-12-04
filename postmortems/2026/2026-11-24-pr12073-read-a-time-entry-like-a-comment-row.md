---
pr: 12073
title: "fix(time-tracking): read a time entry like a comment row"
date: 2026-11-24
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/src/features/time-tracking/components/entry-list.test.tsx"
  - "apps/web/src/features/time-tracking/components/entry-list.tsx"
  - "apps/web/src/features/time-tracking/components/log-time-input.test.tsx"
  - "apps/web/src/features/time-tracking/components/log-time-input.tsx"
  - "apps/web/src/features/time-tracking/components/timer-control.test.tsx"
  - "apps/web/src/features/time-tracking/components/timer-control.tsx"
  - "apps/web/src/features/time-tracking/entry-person.tsx"
  - "apps/web/src/features/time-tracking/task-time-pill.tsx"
  - "apps/web/src/features/time-tracking/tasks-time.tsx"
  - "apps/web/src/features/time-tracking/views/mobile/task-time-sheet.tsx"
  - "apps/web/src/features/time-tracking/views/mobile/tasks-time.test.tsx"
  - "apps/web/src/features/time-tracking/views/mobile/tasks-time.tsx"
  - "apps/web/src/features/time-tracking/views/shared/entries-section.tsx"
  - "apps/web/src/features/time-tracking/views/shared/task-time-props.ts"
  - "apps/web/src/features/time-tracking/views/shared/tasks-time-props.ts"
  - "apps/web/src/features/time-tracking/views/task-time-desktop.test.tsx"
  - "apps/web/src/features/time-tracking/views/tasks-time.test.tsx"
  - "apps/web/src/features/time-tracking/views/tasks-time.tsx"
  - "apps/web/src/features/time-tracking/views/week-cell.tsx"
  - "apps/web/src/lib/i18n/locales/en/time-tracking.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(time-tracking): read a time entry like a comment row

[#12073](https://github.com/macro-inc/macro/pull/12073), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `EntryRow` (`components/entry-list.tsx`) is now a grid modelled on `Message.Layout`: avatar, then the name (`text-sm font-medium`, as `SenderName`) with the span and "timer" after it in `text-xs text-ink-extra-muted tabular-nums` (as `Timestamp`), and the length and ⋯ menu at the end of that line. The note gets its own line under the name, in the comment body's type (`text-base`, `whitespace-pre-wrap`).
- Long notes follow the comment body: they wrap (`wrap-anywhere`, so a long unbroken string breaks instead of widening the popover), are cut to three lines, and get Show more / Show less when they run past them. Comments fold the same way past a taller cut, and CRM's company description already folds at three lines with this toggle, which is what a list row needs.
- The span and "timer" are never cut: when they do not fit beside the name they wrap onto a line under it, and the avatar, length and menu stay on the name's line. A My week cell's popover now has the Time popover's width (it lists the same rows), so a name and a timer's span fit side by side there too.
- Rows that can take a menu keep its 28px slot even when the menu is not theirs (someone else's entry), so every length lines up in one column.
- Days and entries are keyed by day and entry id, so an opened note stays open when the list is read again (a refetch, someone else logging time).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/time-tracking/components/entry-list.test.tsx`
- `apps/web/src/features/time-tracking/components/log-time-input.test.tsx`
- `apps/web/src/features/time-tracking/components/timer-control.test.tsx`
- `apps/web/src/features/time-tracking/views/mobile/tasks-time.test.tsx`
- `apps/web/src/features/time-tracking/views/task-time-desktop.test.tsx`
- `apps/web/src/features/time-tracking/views/tasks-time.test.tsx`

## Prior art

_not recorded_
