---
pr: 8671
title: "fix(calendar): name the weekday of a weekly rule without BYDAY in event details"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/utils/recurrence.test.ts"
  - "apps/web/src/features/calendar/utils/recurrence.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): name the weekday of a weekly rule without BYDAY in event details

[#8671](https://github.com/macro-inc/macro/pull/8671), merged 2026-10-23.

## Symptom

Event details omitted the weekday of a weekly rule with no explicit weekday, while the composer displayed it.

## Root cause

`formatRecurrenceDescription` received the rule but lacked the event's start date, whose weekday the rule implies.

## Fix

`recurrence.ts` accepts the start date and supplies its weekday for a weekly rule without `BYDAY`. `eventRecurrenceDescription` passes the start for the affected surfaces.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar/utils/recurrence.test.ts` covers implied weekly weekdays.

## Prior art

- [#8663](https://github.com/macro-inc/macro/pull/8663): made the composer infer the weekday from the start.
