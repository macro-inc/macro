---
pr: 13392
title: "fix(scheduling): retry a day's times and offer Try again"
date: 2026-12-03
area: "scheduling"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/booking-links.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/browser-test/fixture.tsx"
  - "apps/web/src/features/scheduling/components/booking-picker.tsx"
  - "apps/web/src/features/scheduling/primitives/booking-flow.ts"
  - "apps/web/src/features/scheduling/queries/public.test.ts"
  - "apps/web/src/features/scheduling/queries/public.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(scheduling): retry a day's times and offer Try again

[#13392](https://github.com/macro-inc/macro/pull/13392), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **Retry.** A day's times retry like the booking page's own read: a network failure or any 5xx but 503 is read again up to three times (after 1, 2 and 4 seconds) while the column says "Checking calendars…". A 503 is the exception. For times, the server answers 503 when a host's calendar needs reconnecting or is behind on sync, which seconds of retrying rarely change. A 503, a refused read (400, 404) or a rate limit is answered at once.
- **Try again.** If the read still fails, the times column shows the existing message, "Availability could not be loaded. Please retry or contact the host.", with a secondary **Try again** button. This matches the booking page's own load failure. Try again reads the chosen day again and moves the keyboard to Refresh, which stays on screen while the day loads.
- **State.** `createBookingFlow` keeps the chosen day's times as one state (none, loading, ready, failed), and the picker renders it with one `Switch`. The alert above the calendar is now only for booking rejections.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts`
- `apps/web/src/features/scheduling/browser-test/fixture.tsx`
- `apps/web/src/features/scheduling/queries/public.test.ts`

## Prior art

_not recorded_
