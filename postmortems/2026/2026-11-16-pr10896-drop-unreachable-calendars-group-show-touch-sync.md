---
pr: 10896
title: "fix(calendar): drop unreachable Calendars group, show touch sync errors"
date: 2026-11-16
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/src/features/calendar/components/CalendarSettingsDropdown.tsx"
  - "apps/web/src/features/calendar/components/SourceControls.test.tsx"
  - "apps/web/src/features/calendar/components/SourceControls.tsx"
  - "apps/web/src/features/calendar/components/TurnOffCalendarDialog.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): drop unreachable Calendars group, show touch sync errors

[#10896](https://github.com/macro-inc/macro/pull/10896), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

Three follow-ups to the calendar settings on touch devices:

- The Turn off calendar confirmation read "Your Your calendar at the provider…".
- A calendar whose sync keeps failing carried its error only in the warning mark's `title`/`aria-label`. Touch has no hover, so phones and tablets showed the mark but never the error.
- The calendar gear's dropdown form had a `Calendars` group that listed accounts only. It turns out to be unreachable, so this removes it instead of extending it.

## Fix

- **Turn off dialog** (`TurnOffCalendarDialog.tsx`): drops the repeated word.
- **Sync errors on touch** (`CalendarSourceLabel` in `SourceControls.tsx`, used by the sidebar and the phone settings sheet):
  - With a pointer, the warning mark shows `Sync failed: <error>` in the shared `Tooltip` instead of a native `title`.
  - On touch, the same line is written under the calendar name. The sidebar's calendar rows grow on touch to fit it.
  - The line is `sr-only` without touch, so it is the accessible text on every device, and the mark itself is no longer labelled twice.
  - The subscription (RSS) mark beside it also moves from a native `title` to the shared `Tooltip`, so the two marks behave alike.
- **Removing the unreachable Calendars group** (`CalendarSettingsDropdown.tsx`, `Header.tsx`):
  - Deletes the group from the dropdown form, plus the `isNarrow` prop that gated it.
  - The phone sheet keeps its Calendars section, now gated on having more than one calendar alone. Phones never show the sidebar, and the header was the only reachable caller, always with `isNarrow` true there.
- `docs/agent-guide/calendar.md` describes both.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/SourceControls.test.tsx`

## Prior art

_not recorded_
