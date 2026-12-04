---
pr: 11956
title: "fix(calendar): finish a booking whose visitor hangs up, without an error"
date: 2026-12-01
area: "calendar"
crates:
  - "calendar_scheduling"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/browser-test/fixture.tsx"
  - "apps/web/src/features/scheduling/browser-test/playwright.config.ts"
  - "apps/web/src/features/scheduling/browser-test/vite.config.ts"
  - "apps/web/src/features/scheduling/components/booking-picker.test.tsx"
  - "apps/web/src/features/scheduling/components/booking-picker.tsx"
  - "apps/web/src/features/scheduling/primitives/booking-flow.test.ts"
  - "apps/web/src/features/scheduling/primitives/booking-flow.ts"
  - "apps/web/src/features/scheduling/queries/public.test.ts"
  - "apps/web/src/features/scheduling/queries/public.ts"
  - "apps/web/src/features/scheduling/views/booking-receipt-view.test.tsx"
  - "apps/web/src/features/scheduling/views/booking-receipt-view.tsx"
  - "crates/calendar_scheduling/Cargo.toml"
  - "crates/calendar_scheduling/README.md"
  - "crates/calendar_scheduling/src/domain/service.rs"
  - "crates/calendar_scheduling/src/domain/service/test.rs"
  - "crates/calendar_scheduling/src/inbound/router.rs"
  - "crates/calendar_scheduling/src/inbound/router/test.rs"
  - "crates/calendar_scheduling/src/inbound/router/test/hang_up.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): finish a booking whose visitor hangs up, without an error

[#11956](https://github.com/macro-inc/macro/pull/11956), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

A visitor confirmed a time on a booking link and saw, in red, "We could not verify the response. Your time may already be reserved. Retry this same request to check it; do not make another booking." Pressing Check booking status showed a "Booking is processing" receipt, and the booking was confirmed only about six minutes later. Meanwhile the host saw it under Needs attention.

The trace of that booking POST shows what happened. The browser's fetch failed after about 400 ms ("Failed to fetch"). The calendar-service request span ended after about 190 ms with no response status, while the Google create under it was still running. The booking stayed `processing` at attempt 0 until the recovery worker's five-minute deadline (`scheduling operation recovered`, attempt 1).

The connection dropped on the client side. The browser was a test browser on a shared dev machine, and it aborted in-flight requests when a local network interface changed. Real visitors hit the same thing on a flaky connection. What turned a dropped connection into a six-minute wait is in the calendar service: the booking route reserved the time and then wrote the host's calendar inside the request future. When the client hung up, the server dropped that future at the provider await, and the outcome was never saved. A hang-up 120 ms into a booking POST against dev reproduces it every time: the booking stays `processing`, and recovery confirms it 5 minutes later.

## Fix

```
before:  request ──reserve──create event ✂ client hangs up → future dropped
                                           booking stays processing → recovery at +5 min
after:   request ──spawn(change)──await──✂ client hangs up → only the await is dropped
                   change: reserve → create event → save   (finishes in seconds)
```

The routes that run a calendar operation (book, approve, cancel, reschedule, and the host's change) now run the domain call on its own task and only wait for it. The task keeps the request's span, so the trace stays connected, and it keeps the request's agent attribution (`agent_correlation::context::capture`). A retry of the same request then finds the booking finished. A resend that misses its first attempt's row and then finds the time taken by that attempt returns that booking instead of 409.

When the browser gets no definite answer, it no longer shows an error. The details step shows "Finishing your booking" and resends the same request (same `requestId`, so it can never book twice) after 1, 2, 4, 8, 15 and 15 seconds. After four unanswered resends it says it is taking longer. After six it stops and offers Try again, which resends the same request. A refusal of an automatic resend (a disabled link, a changed host, the booking budget) also pauses with Try again and keeps the request held, because the first send may still be between its reads and its reservation. Only the visitor's own Try again, sent after the first send has long finished, settles a refusal. An answer that arrives after the page closed no longer navigates anywhere. A booking the server answers as still `processing` opens a receipt that says the time is reserved and that the page updates by itself, and it polls every 2 seconds.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts`
- `apps/web/src/features/scheduling/browser-test/fixture.tsx`
- `apps/web/src/features/scheduling/browser-test/playwright.config.ts`
- `apps/web/src/features/scheduling/browser-test/vite.config.ts`
- `apps/web/src/features/scheduling/components/booking-picker.test.tsx`
- `apps/web/src/features/scheduling/primitives/booking-flow.test.ts`
- `apps/web/src/features/scheduling/queries/public.test.ts`
- `apps/web/src/features/scheduling/views/booking-receipt-view.test.tsx`

## Prior art

_not recorded_
