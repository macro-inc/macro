---
pr: 8643
title: "fix(calendar): explain a hidden guest list instead of counting it"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.tsx"
  - "apps/web/src/features/calendar-view/components/EventGuests.test.tsx"
  - "apps/web/src/features/calendar-view/components/EventGuests.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
  - "apps/web/src/features/calendar/hooks/create-guest-invite-controller.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.ts"
  - "apps/web/src/features/calendar/utils/event-guest-editing.test.ts"
  - "apps/web/src/features/calendar/utils/event-guest-editing.ts"
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): explain a hidden guest list instead of counting it

[#8643](https://github.com/macro-inc/macro/pull/8643), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

When the organizer turns See guest list off but leaves Invite others on, a guest's event details showed "1 attendee" and "Only the organizer can invite guests." with no Add guests. Both were wrong. Google gives a guest's copy of a hidden list only the guest, so the count was counting the guest alone. And the organizer did allow inviting: Macro refuses because a full-list write from that incomplete copy would drop everyone else (`ViewerCapabilities::for_guest` in `calendar_events` requires a visible list, and the invite route answers `guest_list_hidden`). Found in the persona walkthrough on dev on October 23.

## Fix

- **Name the hidden list.** `guestListHidden` (`features/calendar/utils/event-guest-editing.ts`) is true for a guest on their own copy (`isSelf` row, not organizing, not a snapshot) whose `guestPolicy.canSeeOtherGuests` is false. The attendees header in event details reads `Guest list hidden` instead of a count, on the desktop popover and the phone drawer, which share `EventAttendeesSection`. The composer's read-only guests pill reads the same and no longer shows `No guests` in its list.
- **Say why adding is unavailable.** `guestInvitesRestrictedReason` returns `Guests cannot be added while the organizer hides the guest list.` when the list is hidden but the organizer lets guests invite or modify, and keeps `Only the organizer can invite guests.` otherwise, including a hidden list with inviting off. The wording is the server's own `guest_list_hidden` message. Event details and the composer's guests pill both use it, so the two surfaces agree.
- **Handle the server's refusal the same way.** A `guest_list_hidden` answer to an invitation (the stored policy was stale) now switches the details to that explanation and toasts it, like `guests_cannot_invite` already did, instead of the generic "Could not send invitations". The `calendar.invite_guests` span records it as `refused`.
- `docs/agent-guide/calendar.md` describes the hidden-list state and how to stub both refusals.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/EventGuests.test.tsx`
- `apps/web/src/features/calendar/components/composer/EventPropertyPills.test.tsx`
- `apps/web/src/features/calendar/utils/event-guest-editing.test.ts`

## Prior art

_not recorded_
