---
pr: 7299
title: "fix(calendar): exclude working locations from upcoming events"
date: 2026-10-01
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts"
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(calendar): exclude working locations from upcoming events

[#7299](https://github.com/macro-inc/macro/pull/7299), merged 2026-10-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Google Calendar working locations were appearing in Upcoming events because the feed ignored their imported event type. Exclude both all-day and hourly working locations while keeping them on the calendar grid and continuing to later query windows to find actual upcoming events. Ordinary events named “Office” remain eligible.

Notification behavior is unchanged: working locations already ignore calendar-default reminders, while explicit reminder overrides remain honored.

Validation:
- 11 targeted tests passed, covering upcoming-event filtering and existing reminder resolution.
- `just check`, `git diff --check`, and full frontend TypeScript checking passed (with a 12 GB Node heap).
- Browser verification was attempted, but the shared browser's CDP connection timed out.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts`

## Prior art

_not recorded_
