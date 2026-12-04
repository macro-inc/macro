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
source: backfilled
---

# fix(calendar): name the account the calendar card needs to fix

[#11409](https://github.com/macro-inc/macro/pull/11409), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

While one of the person's own accounts needed attention, the Calendar sidebar card still read "Connect more calendars" and "Add another account to see your work and personal calendars together." Its button said Turn on calendar or Reconnect calendar for that account, so the headline and the button talked about different things. The calendar view's prompt and the app-wide toast already name the account and say what happened.

## Fix

- `features/sidebar-promotion/core/promotions.ts`: the calendar card has one set of words per account case, taken from the calendar view's prompt and the toast:

  | Case | Headline | Pitch | Button |
  | --- | --- | --- | --- |
  | Calendar access never granted, declined or turned off | Enable calendar | Grant calendar access for <address> to turn it on. | Turn on calendar |
  | A calendar that used to sync and lost its access | Calendar stopped syncing | Reconnect <address> to show its events in Macro again. | Reconnect calendar |
  | An expired grant | Reconnect calendar | Reconnect <address> to resume calendar sync. | Reconnect calendar |

  With no account needing attention, the card keeps "Connect more calendars" and Connect a calendar.
- `features/calendar/hooks/use-calendar-accounts.ts`: each account carries `stoppedSyncing` (`calendarStoppedSyncing`), so the card can tell a calendar that stopped syncing from an expired grant; both stay `reconnect` for the calendar settings menu. Its doc comment no longer says such an inbox reads as `enable`.
- `features/calendar-view/components/ConnectCalendarsPromotion.tsx`: the card renders the case's words and dismiss label. A calendar that stopped syncing is dismissed under its own key, `calendar-accounts:stopped`, as the toast does, so an earlier dismissal of "Connect more calendars" can't hide it. The other cases keep `calendar-accounts`.
  - The card remounts when its id changes, because a sidebar card remembers whether it was shown under the id it mounted with (`createPromotionVisibility`). Without that, a card that switched to the stopped case in one session showed late after a reload. `SidebarPromotion`'s `id` prop now says it's fixed for the card's lifetime.
- Docs: `docs/agent-guide/setup-cards.md` and `docs/agent-guide/calendar.md`.
- Tests: each case's headline, pitch and button; the stopped case shown past an earlier dismissal, and the other cases kept hidden by it; a switch to the stopped case shown at once after a reload.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.test.tsx`
- `apps/web/src/features/calendar/hooks/use-calendar-accounts.test.ts`

## Prior art

_not recorded_
