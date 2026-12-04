---
pr: 13760
title: "fix(calendar): list phone Busy calendars under their account's address"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/views/mobile/busy-calendars.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-settings-page.tsx"
  - "apps/web/src/features/calendar/browser-test/busy-calendars.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/busy-calendars.html"
  - "apps/web/src/features/calendar/browser-test/busy-calendars.tsx"
  - "apps/web/src/features/calendar/browser-test/vite.config.ts"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-04-pr13760-list-phone-busy-calendars-under-their-account-s-address.md"
severity: user-facing
source: written
---

# fix(calendar): list phone Busy calendars under their account's address

[#13760](https://github.com/macro-inc/macro/pull/13760), merged 2026-12-04.

## Symptom

On a phone, Calendar settings → Busy calendars listed every connected
calendar in one flat list. With two Google accounts connected, both
"Holidays in United States" calendars showed as identical rows, so a person
could not tell which account's calendar a switch belonged to.

## Root cause

The phone Settings page, added with the calendar redesign, rendered the Busy
list straight from the flat source list (`view.sources()`), one row per
calendar with only its name. The drawer, the desktop sidebar and desktop
Settings → Calendar fold the same sources by account with
`groupCalendarSourcesByAccount` and show the address above each account's
calendars; the Busy list never did.

## Fix

The Busy list moves into `MobileBusyCalendars` (`views/mobile/busy-calendars.tsx`),
which groups the sources with `groupCalendarSourcesByAccount` and puts each
account's calendars under its address, as the drawer does, in a group named
by that address for screen readers. It reads the page's own availability
query and saves through the page's mutation, so the rows, their save (and its
error after Back) and the requests sent are as before.

## How it was found

A dev walk of the subscription marks, with the same Google holiday calendar
subscribed on two connected accounts.

## Prevention

`busy-calendars.browser.e2e.ts` mounts the real `MobileBusyCalendars` on a
touch phone over the availability endpoints, with a same-named calendar on
two accounts: it reads each account's heading and rows, taps one account's
calendar, and checks only that one is saved and unchecked. It fails when the
component lists the calendars flat, as the page did.

## Prior art

- [#12346](https://github.com/macro-inc/macro/pull/12346) postmortems/2026/2026-11-27-pr12346-mark-subscription-calendars-in-the-phone-calendar.md: added the subscription mark to these rows one by one; the rows still carried no account, so two same-named subscriptions still read the same.
- [#10881](https://github.com/macro-inc/macro/pull/10881) postmortems/2026/2026-11-16-pr10881-toggle-single-calendars-in-the-phone-settings.md: the phone calendar sheet was rebuilt to mirror the sidebar's per-account rows; the later phone Settings page did not follow it.
- [#6179](https://github.com/macro-inc/macro/pull/6179): introduced `groupCalendarSourcesByAccount` for the sidebar, the helper this fix reuses.
- Pattern: phone calendar lists built apart from the sidebar drift from its per-account rows and labels; reuse the sidebar's grouping and label parts rather than rendering sources directly.
