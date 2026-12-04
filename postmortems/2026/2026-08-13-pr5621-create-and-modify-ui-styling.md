---
pr: 5621
title: "fix(calendar): create and modify ui styling"
date: 2026-08-13
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/components/ui/components/Calendar.tsx"
  - "apps/web/src/components/ui/components/Checkbox.tsx"
  - "apps/web/src/components/ui/components/Select.tsx"
  - "apps/web/src/components/ui/index.ts"
  - "apps/web/src/features/calendar/CalendarPage.tsx"
  - "apps/web/src/features/calendar/calendar-view.tsx"
  - "apps/web/src/features/calendar/calendar.css"
  - "apps/web/src/features/calendar/events/EventComposer.tsx"
  - "apps/web/src/features/calendar/events/EventComposerDateTimeRangeFields.tsx"
  - "apps/web/src/features/calendar/events/EventComposerForm.tsx"
  - "apps/web/src/features/calendar/events/EventComposerPropertyPills.tsx"
  - "apps/web/src/features/calendar/events/EventContent.tsx"
  - "apps/web/src/features/calendar/events/EventDateTimeField.tsx"
  - "apps/web/src/features/calendar/events/EventDetails.tsx"
  - "apps/web/src/features/calendar/events/EventDetailsPopover.tsx"
  - "apps/web/src/features/calendar/events/EventEditorDialog.tsx"
  - "apps/web/src/features/calendar/events/EventEditorForm.tsx"
  - "apps/web/src/features/calendar/events/EventRsvpSection.tsx"
  - "apps/web/src/features/calendar/events/RecurrenceBuilder.tsx"
  - "apps/web/src/features/calendar/events/event-mapper.ts"
  - "apps/web/src/features/calendar/events/useEventEditor.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): create and modify ui styling

[#5621](https://github.com/macro-inc/macro/pull/5621), merged 2026-08-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Updates the UI for the event details popover, create event, edit event, and recurrences editor
- Adds drag to create events
- Adds a composer component for creating and editing events with a unified form componen

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
