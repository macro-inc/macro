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
source: enriched
---

# fix(time-tracking): read a time entry like a comment row

[#12073](https://github.com/macro-inc/macro/pull/12073), merged 2026-11-24.

## Symptom

A noted time entry in a task popover placed the note beside the person and left the time and timer label misaligned.

## Root cause

`EntryRow` laid out metadata and optional note text without a shared alignment grid.

## Fix

Use a comment-style grid in `time-tracking/components/entry-list.tsx` for the avatar, metadata, and note. This shared list also serves the mobile sheet and weekly time views.

## How it was found

_not recorded_

## Prevention

Updated `entry-list.test.tsx` and desktop and mobile task time view tests.

## Prior art

None found.
