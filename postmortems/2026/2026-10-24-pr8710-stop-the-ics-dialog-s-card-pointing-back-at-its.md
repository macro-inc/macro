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
source: enriched
---

# fix(email): stop the .ics dialog's card pointing back at its attachment

[#8710](https://github.com/macro-inc/macro/pull/8710), merged 2026-10-24.

## Symptom

Opening a saved calendar attachment could show copy telling the viewer to open the same attachment again.

## Root cause

`CalendarInviteCard` used the saved-invitation status line without knowing it was already inside the attachment dialog.

## Fix

Pass `inCalendarFile` from `email-message.tsx` through the invitation renderer to the card. Use dialog-specific wording when the flag is set.

## How it was found

The PR body records seeing the loop in the dev attachment dialog.

## Prevention

`calendar-invite-card.test.tsx` and `email-message.test.tsx` check the context flag and wording.

## Prior art

None found.
