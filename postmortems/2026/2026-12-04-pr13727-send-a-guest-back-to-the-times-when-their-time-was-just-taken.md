---
pr: 13727
title: "fix(scheduling): send a guest back to the times when their time was just taken"
date: 2026-12-04
area: "scheduling"
crates:
  - "web"
paths:
  - "apps/docs/product/booking-links.mdx"
  - "docs/agent-guide/calendar.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-form/browser-test/fixture.tsx"
  - "apps/web/src/features/block-form/browser-test/preview.browser.e2e.ts"
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/browser-test/fixture.tsx"
  - "apps/web/src/features/scheduling/components/booking-picker.tsx"
  - "apps/web/src/features/scheduling/components/reschedule-form.tsx"
  - "apps/web/src/features/scheduling/core/booking-error.ts"
  - "apps/web/src/features/scheduling/primitives/booking-flow.ts"
  - "apps/web/src/features/scheduling/queries/public.ts"
  - "apps/web/src/lib/i18n/locales"
  - "postmortems/2026/2026-12-04-pr13727-send-a-guest-back-to-the-times-when-their-time-was-just-taken.md"
severity: user-facing
source: written
---

# fix(scheduling): send a guest back to the times when their time was just taken

[#13727](https://github.com/macro-inc/macro/pull/13727), merged 2026-12-04.

## Symptom

A guest who confirmed a time someone else had booked a moment earlier read "The request was not accepted. Check your details and refresh availability before trying again." and stayed on the details step with the taken time still chosen. Their details were fine. Moving a booking to a time that had just gone said "Could not reschedule this meeting. Refresh before trying again."

## Root cause

The scheduling service answers 409 when the chosen time is no longer free: it is not among the open times any more, its day reached the daily limit, or no host can take it. The booking page grouped a 409 with every other refusal (a malformed request, a disabled link, rate limits) under one message about the guest's details, and the reschedule form, which singles out only a 422, treated it as a failure to try again. Neither says what happened or offers the times again.

## Fix

The public booking source maps a 409 from booking or rescheduling to a `TimeTakenError`. The booking flow then says "That time is no longer available. Choose another time.", clears the chosen time, reads the day's times again and returns the guest to them, keeping their name, email and answers. The keyboard lands on the message, as it lands on the finishing status, so a phone scrolls it into view above the month and a screen reader reads it; Available times would have left it out of view. The reschedule form says the same, reads the date's times again without choosing one for the guest and puts the keyboard on its message. A form already closed by the receipt read back, or a page already closed, reads no times. Choosing another time clears the message. Other refusals keep their messages. The message is translated into every interface language. A form's booking step uses the same source and picker, so it behaves the same.

## How it was found

A dev check of the booking page's keyboard fixes booked a time that had just been taken and got the check-your-details message.

## Prevention

The scheduling fixture's "Take the next chosen time" refuses the next booking or new time as taken and drops that time from the times, as the service does; browser tests cover a booking on desktop and phone, a reschedule and a form's booking step, and the existing refused-booking tests now check that other refusals still say to check the details. Unit tests cover the 409 mapping for booking and rescheduling and the flow's return to the day's times.

## Prior art

- [#12812](https://github.com/macro-inc/macro/pull/12812): classified a receipt read's HTTP statuses into typed errors so the page could say what happened; this extends that to booking and rescheduling refusals.
- [#12648](https://github.com/macro-inc/macro/pull/12648): the service also answers 409 while a cancel is in flight, so the mapping is limited to booking and rescheduling; a reschedule refusal still reads the receipt back, which takes the form away when the booking itself changed.
- [#11497](https://github.com/macro-inc/macro/pull/11497): stopped offering reschedule times on days already at their daily limit, one source of this 409.
- [#13392](https://github.com/macro-inc/macro/pull/13392): the day's times read, with its retries and Try again, which the return to the times reuses.
- [#13612](https://github.com/macro-inc/macro/pull/13612) and [#13539](https://github.com/macro-inc/macro/pull/13539): where the keyboard goes after a refusal and when the times replace the details; a taken time follows the same rule, moving the keyboard only when it was left with nowhere to be.
