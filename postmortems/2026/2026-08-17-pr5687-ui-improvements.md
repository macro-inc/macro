---
pr: 5687
title: "fix(calendar): ui improvements"
date: 2026-08-17
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/features/calendar/CalendarPage.tsx"
  - "apps/web/src/features/calendar/CalendarPeriodSelector.tsx"
  - "apps/web/src/features/calendar/CalendarSettingsDropdown.tsx"
  - "apps/web/src/features/calendar/CalendarSetupStatus.tsx"
  - "apps/web/src/features/calendar/calendar-label.ts"
  - "apps/web/src/features/calendar/calendar-view.tsx"
  - "apps/web/src/features/calendar/calendar.css"
  - "apps/web/src/features/calendar/events/EventComposer.tsx"
  - "apps/web/src/features/calendar/events/EventComposerForm.tsx"
  - "apps/web/src/features/calendar/events/EventDetails.tsx"
  - "apps/web/src/features/calendar/events/EventEditorForm.tsx"
  - "apps/web/src/features/calendar/events/EventRsvpSection.tsx"
  - "apps/web/src/features/calendar/events/event-composer-dirty.ts"
  - "apps/web/src/features/calendar/events/useOpenEventComposer.ts"
severity: user-facing
source: enriched
---

# fix(calendar): ui improvements

[#5687](https://github.com/macro-inc/macro/pull/5687), merged 2026-08-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Update calendar time formatting, period selection, and setup UI in the calendar feature. Forward `onDirtyChange` through the calendar event composer registration.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
