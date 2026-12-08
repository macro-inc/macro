---
pr: 14449
title: "fix(calendar): give the keyboard back to the button that opened the turn-off confirmation"
date: 2026-12-07
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/browser-test/turn-off-focus.browser.e2e.ts"
  - "apps/web/src/features/calendar/components/TurnOffCalendarDialog.tsx"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-07-pr14449-give-the-keyboard-back-after-the-turn-off-confirmation.md"
severity: user-facing
source: written
---

# fix(calendar): give the keyboard back to the button that opened the turn-off confirmation

[#14449](https://github.com/macro-inc/macro/pull/14449), opened 2026-12-07.

## Symptom

In Settings → Calendar on desktop, closing the Turn off calendar confirmation
with Escape or Cancel left the keyboard nowhere: focus fell to the page body,
so Tab started again from the top of the app instead of from Disconnect.

## Root cause

`TurnOffCalendarDialog` is opened from a signal (`target`), not from a Kobalte
`Dialog.Trigger`. Kobalte's `onCloseAutoFocus` returns focus to the trigger it
knows, and with none it focuses nothing, so `document.activeElement` became
`body`. On a phone the dialog is a corvu drawer with `restoreFocus`, which
already returned focus to Turn off in the fixture.

## Fix

The dialog remembers the element that held focus when it opened
(`onOpenAutoFocus`, which runs while focus is still on the opener) and, on
close, prevents Kobalte's default and focuses that element again once it is
still connected and enabled, after the dialog's own focus scope lets go. Every
caller (Settings → Calendar, Settings → Email, the phone Calendar settings
page) gets it without changes; the calendar view's settings menu item closes
with its menu, so focus has nowhere to return there.

## How it was found

A keyboard walk of Settings → Calendar on dev.

## Prevention

`turn-off-focus.browser.e2e.ts` in the calendar browser suite opens the real
confirmation from Settings → Calendar's Disconnect by keyboard and mouse and
from the phone page's Turn off, closes it with Escape and Cancel, and checks
the opener holds focus each time. The desktop case failed before the fix.

## Prior art

- #13735: CRM stage confirmations opened from a signal had no trigger for
  Kobalte to return focus to; it returned focus to a connected opener, the
  pattern this fix follows.
- #12772: the held-merge dialog had no trigger to restore focus to; same cause.
- #8731: the attachment chip's calendar file dialog opened without a trigger;
  same cause.
- #221: `createControlledOpenSignal` remembers what held focus when a
  controlled menu opens and returns focus there on close; the same idea, for
  menus.
