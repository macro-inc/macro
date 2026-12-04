---
pr: 13477
title: "fix(calendar): turn on calendar for the inbox the sidebar card names"
date: 2026-12-03
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.test.tsx"
  - "apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.tsx"
  - "docs/agent-guide/setup-cards.md"
severity: user-facing
source: backfilled
---

# fix(calendar): turn on calendar for the inbox the sidebar card names

[#13477](https://github.com/macro-inc/macro/pull/13477), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Calendar sidebar card that names a connected inbox (Enable calendar, Calendar stopped syncing, Reconnect calendar) passed only that inbox's address and scopes to the consent flow, so its button opened the Gmail or Outlook chooser and then started a new connection instead of granting access on the inbox Macro already has. The card now keeps the inbox's provider and link id and passes them, as the calendar settings menu and the Grant access banner do, so the button goes straight to that inbox's consent. A card state remembered before this change no longer parses, so the card waits for the accounts once rather than rendering a button that would still open the chooser.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.test.tsx`

## Prior art

_not recorded_
