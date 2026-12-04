---
pr: 5736
title: "fix(calendar): aim deep links at the event in the URL query"
date: 2026-08-19
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/CalendarBlockAdapter.tsx"
severity: user-facing
source: backfilled
---

# fix(calendar): aim deep links at the event in the URL query

[#5736](https://github.com/macro-inc/macro/pull/5736), merged 2026-08-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Copied `/app/calendar/view?eventId=…` links opened the calendar without selecting the event: in-app opens pass the target through split content props, but URL query params never reach block props, and the calendar adapter never read the query. It now consumes `eventId`/`occurrenceKey` from the URL as its initial aim (the same pattern the channel block uses for its deep-link params), resolving through the mention preview API when the range is absent.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
