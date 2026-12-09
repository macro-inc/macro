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
source: enriched
---

# fix(calendar): drop unreachable Calendars group, show touch sync errors

[#10896](https://github.com/macro-inc/macro/pull/10896), merged 2026-11-16.

## Symptom

Calendar sync warnings on touch devices showed an icon without the error text. The turn-off confirmation repeated a word and the desktop settings dropdown contained an unreachable Calendars group.

## Root cause

The warning relied on hover text and the desktop visibility group was gated on a narrow state that did not render that dropdown.

## Fix

Show sync errors inline on touch and use the shared tooltip with a pointer in `SourceControls.tsx`. Remove the unreachable group in `CalendarSettingsDropdown.tsx` and fix the confirmation wording.

## How it was found

_not recorded_

## Prevention

Add touch and warning display coverage in `features/calendar/components/SourceControls.test.tsx`.

## Prior art

None found.
