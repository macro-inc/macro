---
pr: 9535
title: "fix(calendar): give agents event weekdays instead of ISO dates alone"
date: 2026-11-12
area: "calendar"
crates:
  - "calendar_events"
  - "prompt"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/inbound/toolset.rs"
  - "crates/calendar_events/src/inbound/toolset/list_calendar_events.rs"
  - "crates/calendar_events/src/inbound/toolset/read_calendar_event.rs"
  - "crates/calendar_events/src/inbound/toolset/test.rs"
  - "crates/calendar_events/src/inbound/toolset/test/read_calendar_event.rs"
  - "crates/prompt/src/do_not.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): give agents event weekdays instead of ISO dates alone

[#9535](https://github.com/macro-inc/macro/pull/9535), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Calendar read tools return only ISO instants, so agents name weekdays from memory. A channel reply called Tuesday, November 10, 2026 a Monday.

## Fix

- `ListCalendarEvents` and `ReadCalendarEvent` add `startLocal` and `endLocal`, such as `Tuesday, November 10, 2026, 12:00 AM America/New_York`. Timed events use the user's primary calendar zone, then the event's, then UTC.
- A shared do-not rule tells models to copy or compute a weekday instead of recalling it.

MACRO-4726

Macro agent session: https://macro.com/app/agent/1b09e6b3-dc02-5924-9aa6-706da118c423


Trigger: task_assigned, task https://macro.com/app/task/01a1a77a-345c-79e6-92aa-817c858687ad (fix(ai): agent miscomputes weekdays for dates (called Nov 10 2026 a Monday))

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
