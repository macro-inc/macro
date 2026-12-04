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
source: backfilled
---

# fix(calendar): keep rsvp buttons live during the provider round trip

[#5534](https://github.com/macro-inc/macro/pull/5534), merged 2026-08-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

calendar rsvp buttons now stay live: rollbacks are field-granular so an older failed RSVP can't clobber a newer one, and only the last in-flight RSVP settle refetches so an earlier settle can't revert a later optimistic state.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/calendar/tests/mutations.test.tsx`

## Prior art

_not recorded_
