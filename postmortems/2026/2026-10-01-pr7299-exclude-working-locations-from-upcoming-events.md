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
source: enriched
---

# fix(calendar): exclude working locations from upcoming events

[#7299](https://github.com/macro-inc/macro/pull/7299), merged 2026-10-01.

## Symptom

Google Calendar working locations appeared in Upcoming events.

## Root cause

The upcoming-event feed did not filter the imported event type.

## Fix

Exclude `working_location` events in `apps/web/src/features/meetings/queries/upcoming-calendar-events.ts`. Continue through later windows to find eligible events.

## How it was found

_not recorded_

## Prevention

Test all-day and hourly working locations and later results in `apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts`.

## Prior art

None found.
