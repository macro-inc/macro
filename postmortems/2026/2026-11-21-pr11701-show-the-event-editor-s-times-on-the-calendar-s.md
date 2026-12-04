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
source: enriched
---

# fix(calendar): show the event editor's times on the calendar's clock

[#11701](https://github.com/macro-inc/macro/pull/11701), merged 2026-11-21.

## Symptom

A calendar set to 24-hour time still showed 12-hour labels in the event editor fields and dropdowns.

## Root cause

The shared date and time controls used the locale's hour cycle, with no input for the persisted calendar preference.

## Fix

Add `hour12` to the range and time input components and thread the calendar setting through the event forms. Keep locale formatting when the option is unset.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/date-time-range/time-options.test.ts`, the calendar `EventForm.test.tsx`, and `composer.browser.e2e.ts` cover clock formatting.

## Prior art

None found.
