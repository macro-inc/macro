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
source: enriched
---

# fix(scheduling): retry a day's times and offer Try again

[#13392](https://github.com/macro-inc/macro/pull/13392), merged 2026-12-03.

## Symptom

If availability failed on a public booking page, the selected day had an empty times column and no retry action beside it.

## Root cause

The day's times shared generic error presentation and did not retry transient reads.

## Fix

`booking-flow.ts` represents the selected day's loading and failure states, and the public query retries transient failures with bounded backoff. `booking-picker.tsx` shows Try again in the times column and restores keyboard focus to Refresh when retrying.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/scheduling/queries/public.test.ts` covers retry policy, and `browser-test/booking.browser.e2e.ts` covers the day-level retry action.

## Prior art

- [#13249](https://github.com/macro-inc/macro/pull/13249): Added retry behavior for loading the booking page itself.
