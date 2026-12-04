---
pr: 8692
title: "fix(calendar): set up the calendar view from your own inboxes only"
date: 2026-10-24
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/SetupStatus.test.tsx"
  - "apps/web/src/features/calendar-view/components/SetupStatus.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): set up the calendar view from your own inboxes only

[#8692](https://github.com/macro-inc/macro/pull/8692), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The calendar view's setup overlay counted every inbox in the links list, including ones another Macro user delegated to the viewer, so a delegated inbox could set the state (Enable calendar, Calendar is off, Reconnect) and become the account Grant access or Reconnect started consent for. It now decides and acts on the viewer's own inboxes only, so a delegate with no inbox of their own sees Connect your calendar, the rule the Enable calendar toast (#8639) and the calendar settings already follow. A working calendar the viewer can see, own or shared, still keeps the prompt to the bottom-right pill instead of covering an empty grid, so a delegate whose only working calendar is shared is never blocked.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/SetupStatus.test.tsx`

## Prior art

_not recorded_
