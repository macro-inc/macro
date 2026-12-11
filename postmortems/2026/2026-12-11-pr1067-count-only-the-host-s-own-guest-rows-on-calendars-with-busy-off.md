---
pr: 1067
title: "fix(scheduling): count only the host's own guest rows on calendars with Busy off"
date: 2026-12-11
area: "scheduling"
crates:
  - "calendar_scheduling"
  - "docs"
paths:
  - "apps/docs/product/calendar.mdx"
  - "crates/calendar/calendar_scheduling/README.md"
  - "crates/calendar/calendar_scheduling/outbound/src/macro_services.rs"
  - "crates/calendar/calendar_scheduling/outbound/src/macro_services/test.rs"
  - "crates/calendar/calendar_scheduling/outbound/src/macro_services/test/booking_event.rs"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-11-pr1067-count-only-the-host-s-own-guest-rows-on-calendars-with-busy-off.md"
severity: user-facing
source: written
---

# fix(scheduling): count only the host's own guest rows on calendars with Busy off

[#1067](https://github.com/macro-inc/macro-internal/pull/1067).

## Symptom

A user with another Macro user's inbox delegated to them turned off the Busy switch for that inbox's calendar, yet every meeting the delegator accepted or organized with guests still blocked the delegate's booking, reschedule and agent booking times. On a delegated calendar left on, a meeting the delegator declined freed the delegate's time.

## Root cause

`MacroCalendars::busy` read attendance (`attends_meeting`) and declines from `is_self`. The occurrence listing re-marks `is_self` on the row of the inbox that synced the copy, and since #393 `owned_inboxes` includes delegated inboxes, so on a delegated copy that row is the delegator's. Busy time took "the inbox this copy came through" to mean "the host".

## Fix

`busy` loads the host's own inbox addresses (`own_organizers`) and treats only those attendee rows as the host's, as team availability's `owner_emails` already does. Provider `self` flags (Google: the calendar's owner; Microsoft Graph: none) no longer decide busy time.

## How it was found

A report that a shared calendar turned off for availability still blocked a user's booking times. On the production replica, that user's shared calendar turned out to be a reader calendar on their own inbox, which the listing already re-marks correctly; the blocked slots on their collective link came from the co-host. Reading the listing showed the same rule broken for delegated inboxes.

## Prevention

`macro_services/test.rs` covers a shared reader calendar whose stored `is_self` is the calendar owner, a delegated inbox's primary calendar, Outlook-shaped copies of both, and the decline cases. Five of those tests fail against the old `is_self` rule.

## Prior art

- [#393](https://github.com/macro-inc/macro-internal/pull/393) postmortems/2026/2026-12-09-pr393-allow-rsvp-for-linked-account-inboxes.md: added delegated inboxes to `owned_inboxes` for RSVP and meant non-RSVP paths to keep direct ownership; busy time read the re-marked `is_self` and inherited the delegated rows.
- [#5967](https://github.com/macro-inc/macro/pull/5967) postmortems/2026/2026-08-27-pr5967-decline-reminders-from-owner-inboxes.md: the same mistake in reminders (stored `is_self` naming a coworker on a shared calendar), fixed by matching the owner's inboxes.
- [#10476](https://github.com/macro-inc/macro/pull/10476) postmortems/2026/2026-11-12-pr10476-let-a-calendar-stop-counting-toward-booking.md: introduced the Busy switch and the attendance exception this fix narrows.
