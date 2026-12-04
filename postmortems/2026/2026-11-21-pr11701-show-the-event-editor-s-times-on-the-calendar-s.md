---
pr: 11701
title: "fix(calendar): show the event editor's times on the calendar's clock"
date: 2026-11-21
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/date-time-range/date-time-range-fields.tsx"
  - "apps/web/src/components/date-time-range/time-input.tsx"
  - "apps/web/src/components/date-time-range/time-options.test.ts"
  - "apps/web/src/components/date-time-range/time-options.ts"
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.tsx"
  - "apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts"
  - "apps/web/src/features/calendar/components/composer/EventForm.test.tsx"
  - "apps/web/src/features/calendar/components/composer/event-form-state.ts"
  - "apps/web/src/features/universal-input/browser-test/composer.browser.e2e.ts"
  - "apps/web/src/features/universal-input/views/calendar-draft.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.tsx"
severity: user-facing
source: backfilled
---

# fix(calendar): show the event editor's times on the calendar's clock

[#11701](https://github.com/macro-inc/macro/pull/11701), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `DateTimeRange` (`components/date-time-range`) and its `TimeInput` take an optional `hour12`. It labels the field, the start and end lists and a typed time on that clock, with the same Intl options the calendar's own formatter uses. Unset keeps today's locale clock, so the database, form, property and other hosts are unchanged.
- The event editor's form takes the calendar's `timeFormat` and maps it to `hour12`. Every event editor passes the persisted calendar preference from `useCalendarPreferences`, the shared store that invitation cards outside the calendar already read:
  - `EventComposerSplit`, the calendar's editor, for both the desktop and the phone form.
  - `DraftComposer`, the agent card's draft editor.
  - Home's calendar draft (`universal-input/views/calendar-draft.tsx`). Its "Assumed 7:00 PM for …" hint now uses the calendar's formatter, not a fixed `h:mm a`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/date-time-range/time-options.test.ts`
- `apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts`
- `apps/web/src/features/calendar/components/composer/EventForm.test.tsx`
- `apps/web/src/features/universal-input/browser-test/composer.browser.e2e.ts`
- `apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.test.tsx`

## Prior art

_not recorded_
