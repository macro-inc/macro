---
pr: 13622
title: "fix(calendar): let a phone choose whose time off the calendar shows"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/views/mobile/calendar-sidebar.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "apps/web/src/features/calendar-view/components/TeamOooMemberPicker.tsx"
  - "apps/web/src/features/calendar/browser-test/team-ooo-picker.tsx"
severity: user-facing
source: written
---

# fix(calendar): let a phone choose whose time off the calendar shows

[#13622](https://github.com/macro-inc/macro/pull/13622), opened 2026-12-04.

## Symptom

On a phone or tablet, the calendar menu's Team section offered only the Out of office checkbox. There was no way to choose whose time off the calendar shows, so it stayed on the first five teammates.

## Root cause

The calendar redesign (#11964) switched touch devices from the desktop sidebar to their own menu, `MobileCalendarSidebar`, whose Team section had only the checkbox. Configure and its phone sheet stayed in the desktop sidebar's `CalendarTeamOooSources`, behind an `isTouchDevice()` branch. Since the switch above it sends every touch device to the phone menu, that branch could never render.

## Fix

The phone menu's Team section gets Configure with the number of teammates chosen, and it opens the same picker sheet. Its tap keeps the menu open, as the menu's other rows do: a sidebar row's click closes the phone menu otherwise, and the sheet with it. Both sidebars build the picker's choice with `useTeamOooMemberChoice`. The unreachable desktop branch is removed.

## How it was found

The dev walk of the picker's Select all and Reset (#13568) on a phone found no way to open the picker.

## Prevention

The picker's browser fixture opened the phone sheet from its own stand-in button, so its phone test passed while no phone could reach the sheet. The fixture now mounts the real phone calendar menu on touch, and its stand-in sidebar row closes that menu after a click the row doesn't keep, as the app's shell does. Its phone tests open the sheet from the menu's Configure row and fail without it, or when the row lets the menu close.

## Prior art

- #13568: added Select all and Reset to the picker. Its phone test drove the fixture's stand-in button, which hid this gap.
- #10462: tutorials showed on touch layouts because a shared part used a different device gate than the view switch: a part guarded by a check that disagrees with the switch around it.
- #13125: phone Search opened a channel without the fallback name desktop supplies: a phone path missing a piece the desktop path had.
