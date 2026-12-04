---
pr: 11472
title: "fix(calendar): offer reconnect for revoked mailboxes without calendar"
date: 2026-11-19
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/hooks/use-calendar-accounts.test.ts"
  - "apps/web/src/features/calendar/hooks/use-calendar-accounts.ts"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/setup-cards.md"
severity: user-facing
source: backfilled
---

# fix(calendar): offer reconnect for revoked mailboxes without calendar

[#11472](https://github.com/macro-inc/macro/pull/11472), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

When a mailbox needs a full reconnect and also lacks calendar access, the
calendar view says **Reconnect calendar**, but the calendar sidebar card said
**Enable calendar** / **Turn on calendar** and the calendar settings menu said
**Enable**. Their buttons already ask for email and calendar access together,
so only the action they named was wrong.

## Fix

- `toCalendarAccounts` checks `needs_reauth` before missing calendar access,
  the order the calendar view's setup status uses. A revoked mailbox offers
  `reconnect` whether its calendar access was never granted, lost or turned
  off. The consent each button requests is unchanged (mailbox and calendar,
  for the same account). Every other state maps as before.
- The card reads **Reconnect calendar** / "Reconnect <address> to resume
  calendar sync." with **Reconnect calendar**, and the menu reads
  **Reconnect**.
- Behavior change: for a calendar the user turned off whose mailbox now needs a
  full reconnect, the card and menu say Reconnect instead of Turn on, as the
  calendar view already does. The button does the same as before: it reconnects
  the mailbox and turns calendar back on.
- Tests cover the three revoked cases; they fail on the old mapping.
- The agent guide's calendar menu and setup card entries say so.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/hooks/use-calendar-accounts.test.ts`

## Prior art

_not recorded_
