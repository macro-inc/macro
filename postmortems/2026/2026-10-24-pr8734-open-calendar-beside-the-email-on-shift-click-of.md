---
pr: 8734
title: "fix(email): open Calendar beside the email on shift-click of Open in calendar"
date: 2026-10-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-message/components/calendar-invite-card.tsx"
  - "apps/web/src/features/email-message/core/calendar-invitation.ts"
  - "apps/web/src/features/email-thread/calendar-invitation.test.tsx"
  - "apps/web/src/features/email-thread/calendar-invitation.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(email): open Calendar beside the email on shift-click of Open in calendar

[#8734](https://github.com/macro-inc/macro/pull/8734), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Shift-clicking the invitation card's Open in calendar replaced the email with Calendar, because the card's action took no click event. The card now passes `openInNewSplit` from `shiftKey` (the app's new-split modifier, as in `ChannelCallsTab`), and the email thread forwards it to `openCalendarEventSplit`, which already reuses an open Calendar split and otherwise opens one beside the email; this covers the inline card and the `.ics` dialog. A plain click keeps today's behavior.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-thread/calendar-invitation.test.tsx`

## Prior art

_not recorded_
