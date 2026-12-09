---
pr: 12648
title: "fix(scheduling): keep the booking receipt right through network blips"
date: 2026-12-01
area: "scheduling"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/browser-test/fixture.tsx"
  - "apps/web/src/features/scheduling/core/booking-change.ts"
  - "apps/web/src/features/scheduling/public-booking.tsx"
  - "apps/web/src/features/scheduling/queries/public.ts"
  - "apps/web/src/features/scheduling/queries/receipt.test.ts"
  - "apps/web/src/features/scheduling/views/booking-receipt-view.test.tsx"
  - "apps/web/src/features/scheduling/views/booking-receipt-view.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(scheduling): keep the booking receipt right through network blips

[#12648](https://github.com/macro-inc/macro/pull/12648), merged 2026-12-01.

## Symptom

After a network change the booking receipt could stay unreadable or report cancellation failure before later showing the booking was cancelled.

## Root cause

The receipt read had no retry action, and the UI interpreted a missing mutation response as a refusal while the server continued processing.

## Fix

Offer Try again on receipt load errors. Track unanswered cancel and move requests and reconcile them against the server receipt, using action-specific processing copy and dropping the private-link line once cancelled.

## How it was found

The PR body records seeing the problems on development while a network interface changed.

## Prevention

`apps/web/src/features/scheduling/queries/receipt.test.ts`, `views/booking-receipt-view.test.tsx`, and `browser-test/booking.browser.e2e.ts` cover receipt recovery.

## Prior art

- [#11956](https://github.com/macro-inc/macro/pull/11956): It addressed bookings that complete after the guest disconnects.
