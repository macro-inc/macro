---
pr: 11409
title: "fix(calendar): name the account the calendar card needs to fix"
date: 2026-11-19
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.test.tsx"
  - "apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.tsx"
  - "apps/web/src/features/calendar/hooks/use-calendar-accounts.test.ts"
  - "apps/web/src/features/calendar/hooks/use-calendar-accounts.ts"
  - "apps/web/src/features/sidebar-promotion/core/promotions.ts"
  - "apps/web/src/features/sidebar-promotion/sidebar-promotion.tsx"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/setup-cards.md"
severity: user-facing
source: enriched
---

# fix(calendar): name the account the calendar card needs to fix

[#11409](https://github.com/macro-inc/macro/pull/11409), merged 2026-11-19.

## Symptom

A Calendar sidebar card asked for another account while its action actually needed to repair an existing account.

## Root cause

The promotion used generic acquisition copy even when account attention supplied a specific enable or reconnect action.

## Fix

`ConnectCalendarsPromotion.tsx` and the promotion definitions render copy for the affected account and distinguish permission, stopped sync, and reconnect states.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.test.tsx` and `apps/web/src/features/calendar/hooks/use-calendar-accounts.test.ts` cover attention states.

## Prior art

None found.
