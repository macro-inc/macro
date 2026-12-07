---
pr: 9462
title: "fix(calendar): show each guest's address in event details"
date: 2026-11-03
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/EventDetails.test.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): show each guest's address in event details

[#9462](https://github.com/macro-inc/macro/pull/9462), merged 2026-11-03.

## Symptom

Calendar event details listed guests and the organizer by name alone, making outside
guests difficult to identify or contact.

## Root cause

The attendee item in `EventDetails.tsx` rendered the resolved display name without the
address when they differed.

## Fix

`apps/web/src/features/calendar/components/EventDetails.tsx` passes the address to
`CalendarUserItem` and shows it as a wrapping secondary line. A display name equal to
the address is shown once.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar/components/EventDetails.test.tsx` covers named guests
and address presentation.

## Prior art

None found.
