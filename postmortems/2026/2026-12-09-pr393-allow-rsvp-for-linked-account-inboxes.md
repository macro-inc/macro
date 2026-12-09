---
pr: 393
title: "fix(calendar): allow RSVP for linked account inboxes"
date: 2026-12-09
area: "calendar"
crates:
  - "calendar_events"
  - "web"
paths:
  - ".sqlx/query-04400805d111a434377f4d9908dd191f9b0dab91d722a7710dbd337a6ca14042.json"
  - ".sqlx/query-f98266440be7bf825a29dbf58e3cf826d6ea77ce9037399b328ce7bb00b8e297.json"
  - "apps/web/src/features/calendar/types.test.ts"
  - "apps/web/src/features/calendar/utils/event-interaction.ts"
  - "apps/web/src/lib/queries/calendar/graphql/map.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/map.test.ts"
  - "crates/calendar/calendar_events/core/src/acting.rs"
  - "crates/calendar/calendar_events/core/src/acting/test.rs"
  - "crates/calendar/calendar_events/core/src/capabilities.rs"
  - "crates/calendar/calendar_events/core/src/capabilities/test.rs"
  - "crates/calendar/calendar_events/core/src/changes.rs"
  - "crates/calendar/calendar_events/core/src/changes/test.rs"
  - "crates/calendar/calendar_events/core/src/invitations.rs"
  - "crates/calendar/calendar_events/core/src/invitations/test.rs"
  - "crates/calendar/calendar_events/core/src/labels/test.rs"
  - "crates/calendar/calendar_events/core/src/models.rs"
  - "crates/calendar/calendar_events/core/src/mutations.rs"
  - "crates/calendar/calendar_events/core/src/mutations/invite.rs"
  - "crates/calendar/calendar_events/core/src/mutations/rsvp.rs"
  - "crates/calendar/calendar_events/core/src/mutations/test.rs"
  - "crates/calendar/calendar_events/core/src/mutations/test/guest_policy.rs"
  - "crates/calendar/calendar_events/core/src/mutations/test/invite.rs"
  - "crates/calendar/calendar_events/core/src/mutations/test/join.rs"
  - "crates/calendar/calendar_events/core/src/ports.rs"
  - "crates/calendar/calendar_events/core/src/service.rs"
  - "crates/calendar/calendar_events/outbound/src/pg.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/invitations.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/invitations.rs"
  - "crates/calendar/calendar_events/outbound/src/test_spans.rs"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-09-pr393-allow-rsvp-for-linked-account-inboxes.md"
severity: user-facing
source: written
---

# fix(calendar): allow RSVP for linked account inboxes

[#393](https://github.com/macro-inc/macro-internal/pull/393).

## Symptom

A viewer with a second account linked under their main Macro account (`macro_user_links`) saw `Going? Yes / Maybe / No` on email invitation cards sent to the linked inbox, but clicking any answer failed immediately with `not_attendee` (HTTP 422) before reaching Google or Microsoft. Opening the same invitation in Calendar also hid `Going?` and `(you)` on the linked inbox's guest row.

## Root cause

`CalendarInvitationRepository::invitation_candidates` (`crates/calendar/calendar_events/outbound/src/pg/invitations.rs`) and `get_event_mutation_target` (`crates/calendar/calendar_events/outbound/src/pg.rs`) already authorized inboxes delegated through `macro_user_links` (`primary_macro_id = requester AND link_id = source_link_id`), so the email invitation resolver returned `can_respond: true` with the linked inbox's address as `responding_email`. However, `PgCalendarRepository::owned_inboxes` still filtered `WHERE link.macro_id = $1`, excluding linked accounts whose `email_links.macro_id` remains the child Macro user ID. As a result, `respond_to_event` could not find `responding_email` in `target.actor` and returned `CalendarMutationError::NotAttendee`, while calendar reads (`list_occurrences`, `changes_since`) left `is_self` and `viewer_can.rsvp` unset on linked copies.

## Fix

Extended `PgCalendarRepository::owned_inboxes` to include Gmail and Outlook inboxes linked to the requester via `macro_user_links` (`primary_macro_id = $1 AND link.macro_id <> $1`, probed via leading index `UNION ALL`) tagged with `InboxOwnership::Linked`. `respond_to_event` (extracted to `crates/calendar/calendar_events/core/src/mutations/rsvp.rs`) authorizes `Own` and `Linked` acting inboxes in the same one-way `primary_macro_id -> link_id` direction and records opaque `responding_link_id` and `responding_inbox` (`"own"` | `"linked"`) attributes on the `calendar.respond_to_event` span, while non-RSVP paths (`create_event`, `invite_guests`, `copy_inbox`, `own_organizers`, `event_labels`) keep direct-ownership semantics via `ActorInboxes::owned` / `own_inbox` / `through_owned`. Aligned `CalendarInvitationResolver`, `ViewerCapabilities::for_access`, `ViewerCapabilities::for_occurrence_attendees`, and web `canRsvpToCalendarEvent` / `occurrenceViewerCapabilities` so email invite cards and calendar event details derive `Going?` from the single `ViewerCapabilities.rsvp` rule.

## How it was found

Production telemetry on `calendar.respond_to_event` surfaced repeated `not_attendee` refusals before any provider call on invitations received by a linked inbox.

## Prevention

Added domain unit tests (`acting`, `capabilities`, `invitations`, `mutations`), web unit tests (`types.test.ts`, `map.test.ts`), and an end-to-end PostgreSQL integration test (`linked_inbox_reads_invitations_and_rsvp_target_agree_in_one_direction`) verifying that `CalendarInvitationResolver`, `CalendarService::list_occurrences`, `CalendarMutationServiceImpl::respond_to_event`, and OpenTelemetry span attributes agree for linked inboxes while refusing unlinked sibling inboxes and reverse `child -> primary` access.

## Prior art

- [#8055](https://github.com/macro-inc/macro/pull/8055) postmortems/2026/2026-10-14-pr8055-resolve-email-invitations-for-linked-inboxes.md: Extended `pg/invitations.rs` to resolve email invitations across `macro_user_links` and return the linked inbox's `responding_email`, without extending `owned_inboxes` for RSVP writes or calendar reads.
- [#5892](https://github.com/macro-inc/macro/pull/5892) postmortems/2026/2026-08-26-pr5892-rsvp-as-actor-instead-of-calendar-owner.md: Scoped `owned_inboxes` to `email_links.macro_id = $1` so shared-calendar delegates would not answer as a colleague, inadvertently excluding user-owned second accounts linked via `macro_user_links`.
- [#8556](https://github.com/macro-inc/macro/pull/8556) postmortems/2026/2026-10-22-pr8556-judge-add-guests-by-each-copy-s-own-inbox-and.md: Replaced whole-account attendee matching with per-copy `ActorInboxes::inbox(source_link_id)` in `ViewerCapabilities` and `mark_event`.
- [#8569](https://github.com/macro-inc/macro/pull/8569) postmortems/2026/2026-10-22-pr8569-answer-an-rsvp-without-an-address-as-the-copy-s.md: Made `respond_to_event` without `responding_email` answer through the addressed copy's `source_link_id`.
- [#246](https://github.com/macro-inc/macro-internal/pull/246) postmortems/2026/2026-12-09-pr246-hide-organizer-rsvp-when-no-other-guests-are-invited.md: Hid `Going?` for solo Google organizers in `ViewerCapabilities::for_access` and web `canRsvpToCalendarEvent`.
