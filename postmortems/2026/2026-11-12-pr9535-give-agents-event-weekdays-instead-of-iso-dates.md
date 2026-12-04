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
source: enriched
---

# fix(calendar): give agents event weekdays instead of ISO dates alone

[#9535](https://github.com/macro-inc/macro/pull/9535), merged 2026-11-12.

## Symptom

A calendar agent reply called a Tuesday event Monday.

## Root cause

The calendar read tools returned ISO timestamps without a weekday, leaving the agent to derive or recall it.

## Fix

`list_calendar_events.rs` and `read_calendar_event.rs` return `startLocal` and `endLocal` with weekday and time information. `toolset.rs` formats timed events using the user's primary time zone, the event zone, or UTC.

## How it was found

A channel reply showed the wrong weekday for the stated date.

## Prevention

`crates/calendar_events/src/inbound/toolset/test.rs` and `test/read_calendar_event.rs` cover local calendar time fields.

## Prior art

None found.
