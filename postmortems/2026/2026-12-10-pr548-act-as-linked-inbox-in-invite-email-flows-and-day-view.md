---
pr: 548
title: "fix(calendar): act as linked inbox in invite email flows and day view"
date: 2026-12-10
area: "calendar"
crates:
  - "calendar_events"
  - "email"
  - "web"
paths:
  - ".sqlx/query-0b974594e9fd640c9f46b36801f26664742a647db6ab8d83e5a9fdbb1a7733bc.json"
  - ".sqlx/query-33d49763e7a14175096ec8159fd29477adb647c2d849e37a522fd14a48a8909e.json"
  - ".sqlx/query-d20dd0bf5a8a65ddb9d5d0906020670ca79a6596e2c7abb50a81262a9bc3638a.json"
  - "apps/web/src/features/calendar-view/components/use-forward-event-email.test.ts"
  - "apps/web/src/features/calendar-view/components/use-forward-event-email.ts"
  - "apps/web/src/features/calendar-view/components/use-open-event-email.ts"
  - "apps/web/src/features/email-thread/calendar-invitation-day.test.tsx"
  - "apps/web/src/features/email-thread/calendar-invitation-day.tsx"
  - "apps/web/src/features/email-thread/queries/invitation-conflict.ts"
  - "crates/calendar/calendar_events/core/src/models.rs"
  - "crates/calendar/calendar_events/core/src/ports.rs"
  - "crates/calendar/calendar_events/core/src/service.rs"
  - "crates/calendar/calendar_events/outbound/src/pg.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/export.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/export.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/meeting_copies.rs"
  - "crates/email/email/core/src/event_forward.rs"
  - "crates/email/email/core/src/event_forward/test.rs"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-10-pr548-act-as-linked-inbox-in-invite-email-flows-and-day-view.md"
severity: user-facing
source: written
---

# fix(calendar): act as linked inbox in invite email flows and day view

[#548](https://github.com/macro-inc/macro-internal/pull/548).

## Symptom

When a viewer had a second account's inbox linked under their main Macro account (`macro_user_links`) and opened the linked account's copy of an invitation, `Forward invitation` failed with `"Could not forward the invitation"` (HTTP 404), while `Email guests` and `Forward by email` opened the email composer with `From:` set to the primary account instead of the linked account. On email invitation cards for a meeting held by both the viewer's own inbox and a linked inbox, `View your day` also listed the meeting twice (`This invitation` and `Overlaps this invitation`).

## Root cause

When an inbox is linked through `macro_user_links`, `email_links.macro_id` and `calendar_events.owner_id` remain the child account's Macro user ID. After #393 extended `owned_inboxes` for RSVP and calendar reads, `PgCalendarRepository::meeting_copies` (`crates/calendar/calendar_events/outbound/src/pg.rs`) still filtered `copy_inbox.macro_id = $1 AND candidate.owner_id = $1`, `export::forwarded_copy` (`crates/calendar/calendar_events/outbound/src/pg/export.rs`) filtered `event.owner_id = $2`, and `export::event_export` sorted `is_owned DESC` ahead of `is_requested DESC`. On the frontend, `useOpenEventEmail` and `useForwardEventEmail` opened `email-compose` without `initialInboxId`, leaving `createEmailComposer` to default to `primaryInboxId()`, and `CalendarInvitationDay` deduplicated only the single resolved `eventId` rather than collapsing per-inbox copies sharing canonical meeting identity (`calendar_meeting_uid` + recurrence/occurrence key).

## Fix

Authorized linked-inbox copies in `PgCalendarRepository::meeting_copies` and `export::forwarded_copy` through the one-way `macro_user_links` predicate (`primary_macro_id = requester AND link_id = source_link_id`), kept `organizes` in `meeting_copies` gated on direct ownership, and ordered `is_requested DESC` ahead of `is_owned DESC` in `export::event_export` so forwarding an addressed linked copy exports that copy. Passed `initialInboxId: event.calendar.emailLinkId` when opening `email-compose` from `openEventEmail` and `forwardEventEmail`, and added `calendarMeetingUid` + `deduplicateDayOccurrences` in `apps/web/src/features/email-thread/queries/invitation-conflict.ts` so `CalendarInvitationDay` and `invitationConflicts` collapse sibling own/linked copies into one occurrence row.

## How it was found

Code audit and follow-up testing of linked-inbox invitation flows during the #393 RSVP rollout.

## Prevention

Added PostgreSQL integration tests in `crates/calendar/calendar_events/outbound/src/pg/test/{export.rs,meeting_copies.rs}` and domain tests in `crates/email/email/core/src/event_forward/test.rs` covering linked-inbox forwarding (`sender = linked address`, primary account not a guest) and refusing unlinked viewers, sibling unlinked child inboxes, and reverse `child -> primary` access; plus web unit tests in `use-forward-event-email.test.ts` and `calendar-invitation-day.test.tsx` covering linked-copy `initialInboxId` composer parameters and own+linked duplicate collapsing in `View your day`.

## Prior art

- [#393](https://github.com/macro-inc/macro-internal/pull/393) postmortems/2026/2026-12-09-pr393-allow-rsvp-for-linked-account-inboxes.md: Extended `owned_inboxes` with `InboxOwnership::Linked` (`macro_user_links.primary_macro_id = requester`) for RSVP and calendar reads while leaving `meeting_copies`, `forwarded_copy`, and event-email sender selection unchanged.
- [#9060](https://github.com/macro-inc/macro/pull/9060) postmortems/2026/2026-10-28-pr9060-list-a-calendar-invitation-once-in-view-your-day.md: Deduplicated the standalone `This invitation` line in `CalendarInvitationDay` only against the single resolved `eventId`, leaving sibling copies in other connected or linked inboxes listed twice.
- [#9259](https://github.com/macro-inc/macro/pull/9259) postmortems/2026/2026-10-31-pr9259-list-a-meeting-held-through-exchange-once-in.md: Paired sibling Google and Exchange/Outlook copies of one meeting via `calendar_meeting_uid` rather than raw `ical_uid`.
- [#6939](https://github.com/macro-inc/macro/pull/6939) postmortems/2026/2026-09-25-pr6939-email-inbox-selector.md: Added `initialInboxId` to `email-compose` split parameters for selecting a non-primary connected sending inbox.
- [#8055](https://github.com/macro-inc/macro/pull/8055) postmortems/2026/2026-10-14-pr8055-resolve-email-invitations-for-linked-inboxes.md: Established one-way `macro_user_links.primary_macro_id = requester` authorization scoped to `source_link_id`.
