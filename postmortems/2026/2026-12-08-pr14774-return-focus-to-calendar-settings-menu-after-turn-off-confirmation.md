---
pr: 14774
title: "fix(calendar): return focus to calendar settings menu after turn-off confirmation"
date: 2026-12-08
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/CalendarSettingsDropdown.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarSettingsDropdown.tsx"
  - "apps/web/src/features/calendar/components/TurnOffCalendarDialog.tsx"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-08-pr14774-return-focus-to-calendar-settings-menu-after-turn-off-confirmation.md"
severity: user-facing
source: written
---

# fix(calendar): return focus to calendar settings menu after turn-off confirmation

[#14774](https://github.com/macro-inc/macro/pull/14774), opened 2026-12-08.

## Symptom

On the calendar view, choosing Turn off calendar from the Calendar settings menu
opened the confirmation dialog, and closing it with Escape, Cancel, or a click
outside left keyboard focus on `document.body` so Tab restarted at Create.

## Root cause

`TurnOffCalendarDialog` opens from a signal with no Kobalte `Dialog.Trigger` and
returns focus on close to the `document.activeElement` captured when it opened.
When opened from `CalendarSettingsDropdown`, that element was the menu item,
which unmounted as soon as the menu closed, so `opener.isConnected` was false on
close and focus fell to `document.body`.

## Fix

Added an optional `returnFocus?: () => HTMLElement | undefined` prop to
`TurnOffCalendarDialog` that takes precedence over the captured opener on close,
matching other triggerless dialogs opened from menus. `CalendarSettingsDropdown`
captures its `Dropdown.Trigger` button ref and passes `returnFocus={() => trigger}`,
returning focus to the menu button on both desktop (`onCloseAutoFocus`) and phone
(`onFinalFocus`) without changing the other entry points.

## How it was found

A keyboard walk of the calendar view's Calendar settings menu while verifying
the earlier turn-off focus fix.

## Prevention

`apps/web/src/features/calendar/components/CalendarSettingsDropdown.test.tsx`
mounts the real dropdown and `TurnOffCalendarDialog` in jsdom, verifies the menu
item unmounts before the confirmation closes, and asserts focus returns to the
Calendar settings button after Escape, Cancel, and outside click/tap on both
desktop and phone, as well as preserving the default opener path without
`returnFocus`.

## Prior art

- [#14449](https://github.com/macro-inc/macro/pull/14449) `postmortems/2026/2026-12-07-pr14449-give-the-keyboard-back-after-the-turn-off-confirmation.md`: made `TurnOffCalendarDialog` remember `document.activeElement` on open, leaving out the Calendar settings menu because its item unmounts with the menu.
- [#13082](https://github.com/macro-inc/macro/pull/13082) `postmortems/2026/2026-12-02-pr13082-give-the-list-the-keyboard-back-after-remind-me.md`: dialogs opened from row menus lost focus because the menu item unmounted when the menu closed; callers supply a surviving restore target.
- [#13102](https://github.com/macro-inc/macro/pull/13102) `postmortems/2026/2026-12-02-pr13102-restore-list-keys-after-a-row-menu-s-editor-or.md`: extended explicit focus-return targets to every host opening dialogs from a closing menu.
- [#13735](https://github.com/macro-inc/macro/pull/13735) `postmortems/2026/2026-12-04-pr13735-return-focus-after-the-stage-confirmations-and-label-reset-s-confirm-reset.md`: signal-opened confirmations with no `Dialog.Trigger` need an explicit connected focus target in `onCloseAutoFocus` on desktop and phone.
- [#13283](https://github.com/macro-inc/macro/pull/13283) `postmortems/2026/2026-12-03-pr13283-keep-the-keyboard-after-closing-a-tutorial-video.md`: triggerless dialogs return focus to their entry button via `onCloseAutoFocus`.
