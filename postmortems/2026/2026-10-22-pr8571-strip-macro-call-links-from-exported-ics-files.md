---
pr: 8571
title: "fix(calendar): strip Macro call links from exported .ics files"
date: 2026-10-22
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_scheduling"
paths:
  - "crates/calendar_events/src/domain/ics.rs"
  - "crates/calendar_events/src/domain/ics/test.rs"
  - "crates/calendar_events/src/domain/meeting_links.rs"
  - "crates/calendar_scheduling/src/outbound/macro_services.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): strip Macro call links from exported .ics files

[#8571](https://github.com/macro-inc/macro/pull/8571), merged 2026-10-22.

## Symptom

Downloaded or forwarded calendar files exposed the generated app call join text and location.

## Root cause

The ICS renderer serialized stored descriptions and locations directly even though those fields also carry generated call details.

## Fix

Use `first_macro_call_url` and `strip_macro_call` from `meeting_links.rs` before rendering the ICS fields. Reuse the same detector in `calendar_scheduling`.

## How it was found

_not recorded_

## Prevention

`crates/calendar_events/src/domain/ics/test.rs` checks stripping the call details from exported events.

## Prior art

- [#8555](https://github.com/macro-inc/macro/pull/8555): It removed the same call details from the forward-by-email body.
