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
source: enriched
---

# fix(scheduling): say a receipt link that names no booking isn't valid

[#12812](https://github.com/macro-inc/macro/pull/12812), merged 2026-12-01.

## Symptom

An invalid or expired booking receipt link showed a generic load failure and offered a retry that could not succeed.

## Root cause

The receipt source did not distinguish a permanent refusal of the link from a transient read failure.

## Fix

The receipt query exposes the terminal reason. The receipt view shows invalid-link guidance for refusals and retains retry for transient failures.

## How it was found

_not recorded_

## Prevention

The scheduling `queries/receipt.test.ts`, `views/booking-receipt-view.test.tsx`, and `browser-test/booking.browser.e2e.ts` cover error classification and rendering.

## Prior art

- [#12648](https://github.com/macro-inc/macro/pull/12648): Added booking receipt behavior for temporary network failures.
