---
pr: 8828
title: "fix(calendar): apply an organizer's guest policy to the guest copies Macro holds"
date: 2026-10-26
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
paths:
  - ".sqlx/query-8a8cea9e22035c727ffc658160b81534f9892d2dfee23a908e9c229a8254e50a.json"
  - ".sqlx/query-8c8bcc7cd2858540fdbd081ffd1fe7c36c67e568a6081e8dbbdc2e7f8a5262dd.json"
  - ".sqlx/query-e2c6ce788ac84c8a60bf65ea1bc2c3d8324104cea0765df0e0d7261b813185f9.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/guest_policy.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg/test/guest_policy.rs"
  - "crates/calendar_events/src/outbound/pg/test/meeting_copies.rs"
  - "docs/agent-guide/calendar.md"
  - "services/calendar_service/src/calendar_backfill.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): apply an organizer's guest policy to the guest copies Macro holds

[#8828](https://github.com/macro-inc/macro/pull/8828), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

When an organizer turns off "Invite others", Google takes 4 to 12 seconds to carry the change to its guests' copies (measured on dev: 3.7, 6.5, 7.1, 8.0, 8.2 s; 11-12 s for the first copy of a new event), and Macro's push sync adds up to about 10 s more. A guest who invites someone in that window gets a 200 from Google, yet Google never adds the guest to the organizer's event and mails nobody. The invited person stays listed on the inviting guest's copy for good. Macro kept offering the invite throughout, because the guest's copy still said inviting was allowed.

## Fix

When Macro holds the organizer's own copy of a Google meeting, that copy now decides the guest policy of every copy of the meeting Macro holds, in any user's inbox:

- **The organizer's copy** is the Google source on the calendar Google names as the organizer, which its inbox can write: the address for a primary calendar, the calendar id for a secondary one. This is the copy `organizer_copy_calendar_id` (#8830) routes organizer writes through, and the same rule as `OwnedInbox::organizes`.
- **Every event upsert** (provider sync and Macro's own writes) ends by aligning the meeting (`outbound/pg/guest_policy.rs`). It reads the organizer source's policy and writes it to:
  - every entity of the meeting with that organizer, including the organizer's own entity when its canonical copy is the primary-calendar invitation #8830 describes;
  - every other Google source's projection.

  A guest-side write, or #8830's read-back of the invitation after a routed write, that echoes Google's stale policy therefore can't reopen inviting. Projections drop the key for Google's default, as a fresh sync does, so Google's own later copy of the change compares equal and is skipped.
- The aligned copies get change-log entries on their own inbox. `CalendarEventWriteOutcome::aligned_copies` carries them out, so the mutation path (`CalendarRefreshNotifier`) and the Google backfill (`cg_refresh_calendar`) nudge their owners' clients to refetch.
- The invite route already checks the stored policy before calling Google. Inside the window, a guest's invite is now refused with `guests_cannot_invite` instead of being silently dropped, and the UI and the agent stop offering it as soon as the guest's client refreshes.
- The alignment runs in its own span, `calendar.align_guest_policy` (event, aligned count, error status).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
