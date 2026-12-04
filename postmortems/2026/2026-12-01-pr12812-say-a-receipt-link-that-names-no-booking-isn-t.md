---
pr: 12812
title: "fix(scheduling): say a receipt link that names no booking isn't valid"
date: 2026-12-01
area: "scheduling"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/browser-test/fixture.tsx"
  - "apps/web/src/features/scheduling/core/booking-error.ts"
  - "apps/web/src/features/scheduling/public-booking.tsx"
  - "apps/web/src/features/scheduling/queries/public.ts"
  - "apps/web/src/features/scheduling/queries/receipt.test.ts"
  - "apps/web/src/features/scheduling/views/booking-receipt-view.test.tsx"
  - "apps/web/src/features/scheduling/views/booking-receipt-view.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(scheduling): say a receipt link that names no booking isn't valid

[#12812](https://github.com/macro-inc/macro/pull/12812), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A booking receipt link the server refuses outright, because the token is wrong, the booking no longer exists or the id is malformed, used to show "We could not load this booking…" with a Try again that could never succeed. The receipt source now tells why its read gave up. A refusal of the link itself (404, 403, 401, 410, or 400 for an id that is not one) shows "This booking link isn’t valid. Open it again from your calendar invitation." without Try again. Network errors, server faults, rate limits and unreadable answers keep the existing text and Try again; the receipt's retries already treat them the same way.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts`
- `apps/web/src/features/scheduling/browser-test/fixture.tsx`
- `apps/web/src/features/scheduling/queries/receipt.test.ts`
- `apps/web/src/features/scheduling/views/booking-receipt-view.test.tsx`

## Prior art

_not recorded_
