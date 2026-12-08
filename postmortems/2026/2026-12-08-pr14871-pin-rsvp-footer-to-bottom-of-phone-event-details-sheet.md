---
pr: 14871
title: "fix(calendar): pin RSVP footer to bottom of phone event details sheet"
date: 2026-12-08
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/EventRsvpSection.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/calendar/context/event-rsvp-context.ts"
  - "apps/web/src/features/calendar/types.test.ts"
  - "apps/web/src/features/calendar/utils/event-interaction.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): pin RSVP footer to bottom of phone event details sheet

[#14871](https://github.com/macro-inc/macro/pull/14871).

## Symptom

On a phone viewport, opening a long calendar invitation (with a meeting link, location, description, and attendee list) hid the `Going? Yes / Maybe / No` row below the fold, requiring the invitee to scroll the details sheet before answering.

## Root cause

`EventDetailsDrawer` in `SelectedEventDetails.tsx` rendered `EventRsvpSection` inside `MobileDrawer.ScrollBody`, whereas `EventDetailsPopover` placed it in a non-scrolling `shrink-0` footer sibling. When #6784 pinned the RSVP row on the desktop popover, the phone drawer kept its original inline placement and `EventRsvpSection` suppressed the top divider on mobile (`mobile:border-0`).

## Fix

Extracted `canRsvpToCalendarEvent` in `event-interaction.ts` and shared it between `EventRsvpRoot` and `EventDetailsDrawer`. When the viewer can RSVP, `EventDetailsDrawer` renders `EventRsvpSection` inside a pinned `shrink-0` `<footer>` below `MobileDrawer.ScrollBody` with bottom safe-area padding (`pb-[max(16px,var(--mobile-sheet-safe-padding))]`, or `pb-4` with the virtual keyboard open), strips the scroll body's bottom padding and bottom corner radius (`rounded-b-none pb-0`), and keeps the hairline top border on `EventRsvpRow` so scrolling details separate cleanly from the pinned row. Events without RSVP keep the existing full-height scrolling layout.

## How it was found

Phone-viewport walkthrough of an invitation with a meeting link, location, and description on dev, compared against the desktop popover.

## Prevention

Added pure unit tests for `canRsvpToCalendarEvent` in `apps/web/src/features/calendar/types.test.ts` covering eligible invitations, missing RSVP capability, missing self attendee, cancelled occurrences, and team projections. Sheet layout and touch interaction are verified on a phone viewport with touch emulation (FE-55).

## Prior art

- [#6784](https://github.com/macro-inc/macro/pull/6784) postmortems/2026/2026-09-22-pr6784-scroll-long-event-details-with-rsvp-pinned.md: Pinned the RSVP row outside the scrolling body on the desktop popover while leaving the phone drawer placing it inside `MobileDrawer.ScrollBody`.
- [#5783](https://github.com/macro-inc/macro/pull/5783) postmortems/2026/2026-08-21-pr5783-resilient-solution-for-drawer-height.md: Added `MobileDrawer.ScrollBody` with `flex-auto` and moved safe-area bottom padding onto the scroller so fit-content sheets do not collapse.
- [#8460](https://github.com/macro-inc/macro/pull/8460) postmortems/2026/2026-10-21-pr8460-keep-rsvp-saving-feedback-inside-the-footer.md: Kept saving spinner and RSVP errors inside the padded RSVP footer so feedback stays in place without shifting controls.
