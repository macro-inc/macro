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
source: backfilled
---

# fix(scheduling): keep the booking receipt right through network blips

[#12648](https://github.com/macro-inc/macro/pull/12648), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Three problems on the guest's private booking receipt, all seen on dev while a network interface changed under the browser:

- The first read of the receipt after booking failed on the network change and the page stayed on "We could not load this booking…": the query ran with `retry: false` and the error state had no way to try again, though the booking was confirmed.
- A cancel whose answer was lost read as refused ("Cancellation failed. Your booking has not been marked cancelled."), under a processing heading written for a new booking ("Finishing your booking", "Your time is reserved…"), and then flipped to "Booking cancelled" by itself. The server finishes a cancel or reschedule even when its caller is gone, so a lost answer is not a refusal, and a booking is `processing` while it is made, moved or cancelled.
- A cancelled receipt still said "Keep this private link to reschedule or cancel your booking." with no controls left to do either.

## Fix

- **Receipt read:** the read retries three times (TanStack's 1, 2, 4 s backoff) on a network error, a 500 or another 5xx, never on 404/403 or other 4xx. The error state gets a Try again button that refetches.
- **Lost answer to the guest's own change:** `createBookingReceiptSource` keeps the change whose answer was lost (`UnansweredChange`, in the new `core/booking-change.ts`) and reads the booking back. `changeProgress` decides from the booking what happened. A booking that is cancelled, or at the requested time, settles the change as applied at once. One that is `processing` or being retried keeps it in flight. An unchanged booking keeps it in flight until a read made 10 s after the lost answer, and only then counts it as not applied: the server checks the booking, and for a move the whole new time, before it writes `processing`, so an early read-back can see the booking untouched. The receipt reads every 2 s while the change is in flight, on top of its usual processing/failed polling, so a read-back that also fails keeps trying instead of deciding on stale data. The change is scoped to the booking it was made on. A failure that carries an answer (409, 403, 422…) is still a refusal and shows the existing error.
- **Tracing:** a `scheduling.receipt.unanswered_change` span opens when an answer is lost, parents the first read back, and ends when the booking settles the change. It records the booking id, the change kind and the outcome (`applied`, `not-applied`, `superseded`, `left`), so its duration and outcomes show whether the 10 s window fits the server.
- **The view** shows "Cancelling your booking" / "Moving your booking" while the guest's change is in flight, with no actions, and shows a failure only once the settle window has passed with the booking unchanged. Any other `processing` booking reads "Updating your booking" with a status line that fits every change. The status line and the private-link line are left out on a cancelled receipt, which also drops the empty paragraph that padded the card.
- The heading, icon and status line moved from nested ternaries into small functions with early returns. The existing strings are unchanged apart from the processing ones.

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
