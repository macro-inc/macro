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
source: enriched
---

# fix(calendar): turn on calendar for the inbox the sidebar card names

[#13477](https://github.com/macro-inc/macro/pull/13477), merged 2026-12-03.

## Symptom

The Calendar sidebar's Enable or Reconnect button could open a provider picker and start a new connection for an inbox already connected.

## Root cause

`ConnectCalendarsPromotion` passed scopes and an address without the connected inbox's provider or link ID.

## Fix

`ConnectCalendarsPromotion.tsx` stores the provider and link ID and passes them to the consent flow. The updated card schema requires those fields before displaying a cached action.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.test.tsx` verifies the consent arguments target the selected inbox.

## Prior art

- [#11409](https://github.com/macro-inc/macro/pull/11409): Earlier change identifying the affected account on the calendar card.
