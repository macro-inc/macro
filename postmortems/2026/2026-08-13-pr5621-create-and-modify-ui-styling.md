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
source: enriched
---

# fix(calendar): create and modify ui styling

[#5621](https://github.com/macro-inc/macro/pull/5621), merged 2026-08-13.

## Symptom

_not recorded_

## Root cause

Calendar event creation and editing used separate UI paths.

## Fix

Register `calendar-event-compose` in `componentRegistry.tsx` and use a shared `EventComposer` with a unified form for creating or updating events. Add drag-to-create and update the event details and recurrence editor presentation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
