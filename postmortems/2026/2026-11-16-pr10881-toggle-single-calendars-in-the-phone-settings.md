---
pr: 10881
title: "fix(calendar): toggle single calendars in the phone settings sheet"
date: 2026-11-16
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/CalendarSettingsDropdown.tsx"
  - "apps/web/src/features/calendar/components/SourceControls.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): toggle single calendars in the phone settings sheet

[#10881](https://github.com/macro-inc/macro/pull/10881), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

On phones (and in the iOS app, which runs the same bundle) the calendar view's gear sheet grouped its Calendars section by account only, so the obvious place to hide one calendar had no per-calendar choice. Phones never show the calendar sidebar, which is where desktop does this, and the per-calendar rows were reachable only through More views › Settings › Calendar.

## Fix

- `CalendarSettingsDropdown.tsx`: the phone sheet's Calendars section now mirrors the desktop sidebar's `SourceControls`. Each account row still shows or hides all of its calendars (a minus when only some show); a trailing 44px caret (`Expand <address>`, `aria-expanded`) opens one check row per calendar. Accounts start collapsed, as in the sidebar; expansion is held by account key so a calendar list refetch doesn't fold them. The rows write the same browser-local visibility store, so the sheet, the desktop sidebar and Settings › Calendar always agree.
- `SourceControls.tsx`: the sidebar's account and calendar labels (swatch, name, sync-failure and subscription marks) are extracted as `CalendarAccountLabel` / `CalendarSourceLabel`, so both surfaces render the same label. The sidebar's markup is otherwise unchanged.
- The sheet's content moves into `MobileDrawer.ScrollBody`, per the phone-sheet convention: expanded accounts can make the sheet taller than the screen, and the handle now stays pinned while the list scrolls.
- `docs/agent-guide/calendar.md` describes the new phone path.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
