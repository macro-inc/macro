---
pr: 5534
title: "fix(calendar): keep rsvp buttons live during the provider round trip"
date: 2026-08-10
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/events/EventRsvpSection.tsx"
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/queries/calendar/tests/mutations.test.tsx"
severity: user-facing
source: enriched
---

# fix(calendar): keep rsvp buttons live during the provider round trip

[#5534](https://github.com/macro-inc/macro/pull/5534), merged 2026-08-10.

## Symptom

Calendar RSVP buttons became unavailable during provider writes. Overlapping responses could also be rolled back or refreshed out of order.

## Root cause

`EventRsvpSection` disabled actions while pending, and the mutation code used shared rollback and refresh behavior that did not track the current writer per occurrence.

## Fix

`EventRsvpSection.tsx` leaves RSVP controls enabled. `apps/web/src/lib/queries/calendar/mutations.ts` rolls back only occurrences still owned by the failing mutation and refetches when the final in-flight RSVP settles.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/calendar/tests/mutations.test.tsx` adds controlled overlapping RSVP results to exercise optimistic response ordering.

## Prior art

- [#5533](https://github.com/macro-inc/macro/pull/5533): Earlier correction to per-occurrence RSVP state and response scope.
