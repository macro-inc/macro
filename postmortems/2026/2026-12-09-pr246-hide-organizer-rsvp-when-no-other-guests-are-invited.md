---
pr: 246
title: "fix(calendar): hide organizer RSVP when no other guests are invited"
date: 2026-12-09
area: "calendar"
crates:
  - "calendar_events"
  - "web"
paths:
  - "apps/web/src/features/calendar/types.test.ts"
  - "apps/web/src/features/calendar/utils/event-interaction.ts"
  - "apps/web/src/lib/queries/calendar/graphql/map.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/map.test.ts"
  - "crates/calendar/calendar_events/core/src/capabilities.rs"
  - "crates/calendar/calendar_events/core/src/capabilities/test.rs"
  - "crates/calendar/calendar_events/core/src/models.rs"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-09-pr246-hide-organizer-rsvp-when-no-other-guests-are-invited.md"
severity: user-facing
source: written
---

# fix(calendar): hide organizer RSVP when no other guests are invited

[#246](https://github.com/macro-inc/macro-internal/pull/246).

## Symptom

Opening a Google calendar event the viewer created without inviting anyone else displayed a `Going? Yes / Maybe / No` row at the bottom of the phone event details sheet and desktop event details popover alongside the organizer's sole attendee row.

## Root cause

Creating an event on a primary calendar inserts the organizer into `attendees` as an accepted attendee (`ensure_organizer_attendee` in `mutations.rs`), and `ViewerCapabilities::for_access` in `crates/calendar/calendar_events/core/src/capabilities.rs` granted the organizer `rsvp: is_guest && is_google`, where `is_guest` checked only whether the copy's inbox matched any row in `attendees`. Having one's own organizer attendee row counted as being an invited guest even when no other attendees existed.

## Fix

In `ViewerCapabilities::for_access`, require at least one attendee outside the copy's inbox (`!inbox.matches(&attendee.email)`) before granting `rsvp` on the organizer branch (`rsvp: is_guest && has_other_guests && is_google`), leaving all other capabilities and guest branches untouched. In `canRsvpToCalendarEvent` (`apps/web/src/features/calendar/utils/event-interaction.ts`), align the occurrence-level attendee check (`!event.viewerCan.organize || event.attendees.some((attendee) => !attendee.isSelf)`) so single-occurrence guest removals and pre-release cached organizer events agree while preserving RSVP for non-organizer guests on hidden guest lists.

## How it was found

Phone- and desktop-viewport walkthrough of a solo Google event on dev after pinning the mobile RSVP footer.

## Prevention

Added unit tests in `crates/calendar/calendar_events/core/src/capabilities/test.rs` for an organizer listed alone, a guest listed alone on a hidden guest list, an Outlook guest on an Outlook meeting, and solo versus multi-guest events on a writable secondary Google calendar, plus unit tests in `apps/web/src/features/calendar/types.test.ts` for `canRsvpToCalendarEvent` with solo and multi-guest organizers and hidden-list guests.

## Prior art

- [#8947](https://github.com/macro-inc/macro/pull/8947) postmortems/2026/2026-10-28-pr8947-name-outlook-calendars-and-hide-organizer-rsvp-on.md: Narrowed organizer RSVP in `ViewerCapabilities::for_access` to `is_guest && is_google` while preserving RSVP for Google organizers on meetings with guests.
- [#5891](https://github.com/macro-inc/macro/pull/5891) postmortems/2026/2026-08-25-pr5891-include-the-organizer-as-an-accepted-guest.md: `create_event` inserts the primary-calendar creator into `attendees` as an accepted attendee even when no guests were supplied.
- [#8830](https://github.com/macro-inc/macro/pull/8830) postmortems/2026/2026-10-26-pr8830-let-a-secondary-calendar-s-owner-edit-the-events.md: Secondary Google calendars use `@group.calendar.google.com` as `organizer_email` and list the creator with `is_organizer: false`, so organizer checks key off `is_organizer` / `viewerCan.organize`.
- [#8643](https://github.com/macro-inc/macro/pull/8643) postmortems/2026/2026-10-23-pr8643-explain-a-hidden-guest-list-instead-of-counting-it.md: A non-organizer guest's copy of a Google event with `canSeeOtherGuests: false` can list only the viewer's own `isSelf` attendee row, so requiring another attendee applies only when the viewer organizes the event.
- [#14871](https://github.com/macro-inc/macro/pull/14871) postmortems/2026/2026-12-08-pr14871-pin-rsvp-footer-to-bottom-of-phone-event-details-sheet.md: Extracted `canRsvpToCalendarEvent` in `event-interaction.ts` as the shared web RSVP gate for desktop and mobile event details.
