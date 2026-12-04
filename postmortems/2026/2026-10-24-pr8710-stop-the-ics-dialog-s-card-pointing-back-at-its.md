---
pr: 8710
title: "fix(email): stop the .ics dialog's card pointing back at its attachment"
date: 2026-10-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-message/components/calendar-invite-card.test.tsx"
  - "apps/web/src/features/email-message/components/calendar-invite-card.tsx"
  - "apps/web/src/features/email-message/views/email-message.test.tsx"
  - "apps/web/src/features/email-message/views/email-message.tsx"
  - "apps/web/src/features/email-thread/calendar-invitation.tsx"
  - "apps/web/src/features/email-thread/email-thread.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(email): stop the .ics dialog's card pointing back at its attachment

[#8710](https://github.com/macro-inc/macro/pull/8710), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

Opening a calendar attachment shows its event card in a dialog (a drawer on phones, #8650). When the card falls back to the saved invitation, its status line reads "Saved invitation. Open the original email or invitation attachment for more options." This happens, for example, with a forwarded event that is not on the viewer's calendar. Inside the dialog, that line sends the viewer to the attachment they just opened (seen on dev on October 23).

## Fix

- `InvitationRenderOptions` gets `inCalendarFile`. The attachment dialog in `email-message.tsx` sets it. `email-thread.tsx` passes it to `EmailCalendarInvitation`, and `EmailCalendarInvitation` passes it to both of its `CalendarInviteCard`s: the saved card and the calendar-connected one.
- `CalendarInviteCard`'s saved-invitation status line (no match on the viewer's calendars, or no calendar lookup) reads "Saved invitation." when `inCalendarFile` is set. The card in the email keeps the full sentence. Every other status line (disconnected, ambiguous, syncing, unavailable, read-only, stale) is the same in both places, because none of them points at the attachment.
- Tests cover the card's two copies and the dialog passing the flag. `docs/agent-guide/calendar.md` describes the dialog's copy.

The line is dropped in the dialog, not reworded to point at Download .ics. The card does not know whether its host shows a download action, so the shorter line is correct for every host.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-message/components/calendar-invite-card.test.tsx`
- `apps/web/src/features/email-message/views/email-message.test.tsx`

## Prior art

_not recorded_
