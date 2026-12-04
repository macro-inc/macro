---
pr: 11174
title: "fix(calendar): stop naming Google in the connect more calendars card"
date: 2026-11-18
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.test.tsx"
  - "apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.tsx"
  - "apps/web/src/features/sidebar-promotion/browser-test/promotions.browser.e2e.ts"
  - "apps/web/src/features/sidebar-promotion/browser-test/promotions.tsx"
  - "apps/web/src/features/sidebar-promotion/core/promotions.ts"
  - "docs/agent-guide/setup-cards.md"
severity: user-facing
source: backfilled
---

# fix(calendar): stop naming Google in the connect more calendars card

[#11174](https://github.com/macro-inc/macro/pull/11174), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

The Calendar sidebar's "Connect more calendars" card told every user to "Add another Google account", including users whose only account is on Outlook. Its button already opens the provider chooser, which offers Microsoft whenever the server offers this user Outlook connections, so only the card itself named the wrong provider.

## Fix

- `sidebar-promotion/core/promotions.ts`: the pitch now reads "Add another account to see your work and personal calendars together." It names no provider. The dismissal id is unchanged, so a card someone dismissed stays dismissed.
- `calendar-view/components/ConnectCalendarsPromotion.tsx`: Outlook's logo joins Google Calendar's while the server offers this user Outlook. It uses the same `useOutlookAvailable` check as the chooser and Settings, so the logos match what the button offers. The availability read runs only while the card applies, so a user who already has two calendar accounts makes no extra request. Until the read answers, the card shows Google Calendar's logo alone.
- Tests: the card names no provider, and it shows the Outlook logo only while Outlook is offered.
- `docs/agent-guide/setup-cards.md`: describes the chooser, the neutral pitch and the logos.

Unrelated fix included: the sidebar promotions browser test still expected three cards after the Chat card made it four, so it failed. It now expects four, and once again checks that every pitch, this one included, stays on two lines at the default sidebar width.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.test.tsx`
- `apps/web/src/features/sidebar-promotion/browser-test/promotions.browser.e2e.ts`
- `apps/web/src/features/sidebar-promotion/browser-test/promotions.tsx`

## Prior art

_not recorded_
