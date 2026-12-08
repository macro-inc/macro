---
pr: 13819
title: "fix(calendar): start every phone settings row on one edge"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/views/mobile/calendar-settings-page.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-settings-parts.tsx"
  - "apps/web/src/features/calendar/browser-test/settings-language.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/settings-routes.ts"
  - "apps/web/src/features/calendar/browser-test/settings-rows.browser.e2e.ts"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-04-pr13819-start-every-phone-settings-row-on-one-edge.md"
severity: user-facing
source: written
---

# fix(calendar): start every phone settings row on one edge

[#13819](https://github.com/macro-inc/macro/pull/13819), opened 2026-12-04.

## Symptom

On a phone, the Calendar settings page's rows started at three left edges: the
rows with a choice (Week starts on, Time format, Share with teammates) at 29px,
Busy calendars and Connect another account at 41px, and every other row at
32px.

## Root cause

Each kind of row set its own inset. `CalendarSettingsRow` pads its content by
16px. The choice rows are one `Button` whose `px-3` plus the button's 1px border
came to 13px. Busy calendars and Connect another account put a padded ghost
`Button` inside a `CalendarSettingsRow`, so both paddings applied.

## Fix

`CalendarSettingsButtonRow` is the one way to make a row that is a single
button: a full-width `row` button whose 15px padding and 1px border put its text
on the other rows' 16px edge, and its end on theirs. The choice rows, Busy
calendars and Connect another account use it, the last two keeping their 56px
height. Both of those now set their label in the other labels' 16px regular
text, instead of a small button's 14px medium, and Busy calendars' label in
their color instead of the ghost button's muted one.

## How it was found

A dev walk of the phone settings page at 390px.

## Prevention

`settings-rows.browser.e2e.ts` opens the real `MobileCalendarSettingsPage` at
390px with touch and measures where each card row's first word, icon or
checkbox starts, on the page and on its Busy calendars page, at a 16px and a
24px root font (iOS Dynamic Type sets the root size); it fails naming any row
off the shared edge. It failed on the five rows above before the fix, and at
24px on a fixed `15px` button inset that matched the rows' `px-4` only at 16px.
The Calendar agent guide says a single-button row is a
`CalendarSettingsButtonRow`, never a button nested in a `CalendarSettingsRow`.

## Prior art

- #12184: phone list headings and rows each had their own gutter; it gave them
  one shared leading inset and a layout test. The same cause, in Agents.
- #13773: the last change to these settings rows (room under the last row for
  the notifications prompt), whose fixture this test reuses.
- #13760: moved Busy calendars into its own page grouped by account; its rows
  were already on the shared edge.
